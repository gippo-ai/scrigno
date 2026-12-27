//! Serving one connection: list keys, bind to a server, sign after unlock and approval.

use super::protocol::{
    Reader, SSH_AGENT_FAILURE, SSH_AGENT_IDENTITIES_ANSWER, SSH_AGENT_SIGN_RESPONSE, SSH_AGENT_SUCCESS,
    SSH_AGENTC_EXTENSION, SSH_AGENTC_REQUEST_IDENTITIES, SSH_AGENTC_SIGN_REQUEST, put_string,
};
use super::request::{Binding, SESSION_BIND, SignKind, classify, fingerprint_of, parse_session_bind};
use super::types::{Activity, AgentKey, Approval, HostInfo, Pending, PendingKind, SignRequest, scope_of, summarize};
use super::{Agent, COOLDOWN, MAX_PENDING, known_hosts, limits};
use crate::idle::Activity as Since;
use crate::peer::{exe_hash, is_same_user, peer_process, session_id};
use crate::ssh::keys::{FLAG_RSA_SHA2_256, FLAG_RSA_SHA2_512};
use crate::vault::{ApprovalDuration, AuthModel, outcome};
use ssh_key::private::KeypairData;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

/// Bindings kept per connection: one per SSH session on it, and a client rarely has more than a few.
const MAX_BINDINGS: usize = 16;

/// What the agent knows about one connection: who is on the other end, and which servers it is bound to.
pub(super) struct Conn {
    pid: i32,
    /// Unix session id (terminal) of the peer.
    sid: i32,
    path: String,
    process: String,
    /// SHA-256 of the peer's program, read at the first signing request (`Some(None)`: could not be read).
    exe: Option<Option<[u8; 32]>>,
    bindings: Vec<Binding>,
    /// Some session on this connection came through agent forwarding. Kept apart from `bindings` and never cleared,
    /// so nothing sent later on the connection can make it look local again.
    forwarded: bool,
    /// A binding on this connection was refused (a host key or signature that cannot be checked, or one too many). It may
    /// have been the one saying that the connection is forwarded, so this is never cleared either.
    binding_refused: bool,
}

impl Conn {
    pub(super) fn new(pid: i32, sid: i32, path: String, process: String) -> Self {
        Conn {
            pid,
            sid,
            path,
            process,
            exe: None,
            bindings: vec![],
            forwarded: false,
            binding_refused: false,
        }
    }

    /// A connection from nobody in particular, for tests and the fuzzers.
    #[cfg(any(test, fuzzing))]
    pub(super) fn anonymous(process: &str) -> Self {
        Conn::new(0, 0, String::new(), process.into())
    }

    /// Some session on this connection came through agent forwarding.
    fn forwarded(&self) -> bool {
        self.forwarded
    }

    /// It did, or it may have: the binding that would say so was refused.
    fn may_be_forwarded(&self) -> bool {
        self.forwarded || self.binding_refused
    }

    fn exe_hash(&mut self) -> Option<[u8; 32]> {
        let (pid, path) = (self.pid, &self.path);
        *self.exe.get_or_insert_with(|| exe_hash(pid, path))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Agent {
    pub(super) fn serve(&self, mut stream: crate::ipc::Stream) {
        if !is_same_user(&stream) {
            return;
        }
        let (pid, path) = peer_process(&stream);
        let process = crate::peer::display_name(&path);
        let mut conn = Conn::new(pid, session_id(pid), path, process);
        loop {
            let mut len = [0u8; 4];
            if stream.read_exact(&mut len).is_err() {
                return;
            }
            let n = u32::from_be_bytes(len) as usize;
            if n == 0 || n > 256 * 1024 {
                return;
            }
            let mut msg = vec![0u8; n];
            if stream.read_exact(&mut msg).is_err() {
                return;
            }
            let reply = self.handle(&mut conn, &msg);
            let mut out = (reply.len() as u32).to_be_bytes().to_vec();
            out.extend_from_slice(&reply);
            if stream.write_all(&out).is_err() {
                return;
            }
        }
    }

    fn wait_unlocked(&self, conn: &Conn) -> bool {
        let id = self.with(|s| {
            if s.unlocked {
                return None;
            }
            s.next_id += 1;
            let id = s.next_id;
            s.pending.push(Pending {
                id,
                kind: PendingKind::Unlock,
                process: conn.process.clone(),
                process_path: conn.path.clone(),
                pid: conn.pid,
                exe_sha256: None,
            });
            Some(id)
        });
        let Some(id) = id else { return true };
        self.repaint();
        let deadline = Instant::now() + self.prompt_timeout();
        let (m, cv) = &*self.inner;
        let mut g = m.lock().unwrap();
        while !g.unlocked && Instant::now() < deadline && g.pending.iter().any(|p| p.id == id) {
            g = cv.wait_timeout(g, Duration::from_millis(500)).unwrap().0;
        }
        g.pending.retain(|p| p.id != id);
        let unlocked = g.unlocked;
        drop(g);
        // wake the window, or a request that ran out stays on screen
        self.repaint();
        unlocked
    }

    pub(super) fn handle(&self, conn: &mut Conn, msg: &[u8]) -> Vec<u8> {
        let mut r = Reader::new(msg);
        let Some(kind) = r.u8() else {
            return vec![SSH_AGENT_FAILURE];
        };
        match kind {
            SSH_AGENTC_REQUEST_IDENTITIES => {
                if !self.wait_unlocked(conn) {
                    return vec![SSH_AGENT_IDENTITIES_ANSWER, 0, 0, 0, 0];
                }
                // the server the connection is for, when it has said so: a key limited to others is not offered to it
                let bound = conn.bindings.last().map(|b| b.fingerprint.as_str());
                self.with(|s| {
                    let fits = |k: &&AgentKey| bound.is_none_or(|server| limits::covers(&k.servers, server));
                    let keys: Vec<_> = s.keys.iter().filter(fits).collect();
                    let mut out = vec![SSH_AGENT_IDENTITIES_ANSWER];
                    out.extend_from_slice(&(keys.len() as u32).to_be_bytes());
                    for k in keys {
                        put_string(&mut out, &k.blob);
                        put_string(&mut out, k.title.as_bytes());
                    }
                    out
                })
            }
            SSH_AGENTC_SIGN_REQUEST => {
                let (Some(blob), Some(data), Some(flags)) = (r.string(), r.string(), r.u32()) else {
                    return vec![SSH_AGENT_FAILURE];
                };
                if !self.wait_unlocked(conn) {
                    return vec![SSH_AGENT_FAILURE];
                }
                self.sign_request(conn, &blob, &data, flags)
            }
            SSH_AGENTC_EXTENSION => match r.string().as_deref() {
                Some(name) if name == SESSION_BIND.as_bytes() => match parse_session_bind(&mut r) {
                    // a full connection refuses more (as OpenSSH's agent does) rather than forget an older binding
                    Some(binding) if conn.bindings.len() < MAX_BINDINGS => {
                        conn.forwarded |= binding.forwarded;
                        conn.bindings.push(binding);
                        vec![SSH_AGENT_SUCCESS]
                    }
                    _ => {
                        conn.binding_refused = true;
                        vec![SSH_AGENT_FAILURE]
                    }
                },
                _ => vec![SSH_AGENT_FAILURE],
            },
            _ => vec![SSH_AGENT_FAILURE],
        }
    }

    fn sign_request(&self, conn: &mut Conn, blob: &[u8], data: &[u8], flags: u32) -> Vec<u8> {
        // the key, and what the person has already approved
        let found = self.with(|s| {
            let k = s.keys.iter().find(|k| k.blob == blob)?;
            Some((
                k.title.clone(),
                k.fingerprint.clone(),
                k.vault.clone(),
                matches!(k.key.key_data(), KeypairData::Rsa(_)),
                k.confirm_each_use,
                k.servers.clone(),
            ))
        });
        let Some((title, fp, vault, is_rsa, confirm_each_use, servers)) = found else {
            return vec![SSH_AGENT_FAILURE];
        };

        // the legacy RSA signature hashes with SHA-1: refuse it unless the person has allowed it
        let sha2 = flags & (FLAG_RSA_SHA2_256 | FLAG_RSA_SHA2_512) != 0;
        if is_rsa && !sha2 && !self.with(|s| s.allow_sha1_rsa) {
            self.log_unasked_refusal(
                conn,
                &title,
                t!(
                    "ssh-rsa signature with SHA-1: turned off in the settings",
                    "firma ssh-rsa con SHA-1: disattivata nelle impostazioni"
                ),
            );
            return vec![SSH_AGENT_FAILURE];
        }

        // what is being signed, and for which server
        let classified = classify(data, blob);
        let binding = classified
            .session_id
            .as_ref()
            .and_then(|id| conn.bindings.iter().find(|b| &b.session_id == id));
        let host_key = match (&classified.kind, binding) {
            (
                SignKind::Login {
                    host_key: Some(named), ..
                },
                Some(b),
            ) if *named != b.host_key => {
                // the signed data names one server, the verified binding another: something is wrong
                self.log_unasked_refusal(
                    conn,
                    &title,
                    t!(
                        "the server in the request does not match the connection",
                        "server incoerente tra richiesta e connessione"
                    ),
                );
                return vec![SSH_AGENT_FAILURE];
            }
            (
                SignKind::Login {
                    host_key: Some(named), ..
                },
                _,
            ) => Some(named.clone()),
            // whoever is at the far end of a forwarded connection can sign the identifier of its own session with another
            // server, and so pass that one off as itself: there, only a server named in the signed data counts
            (_, Some(b)) if !conn.may_be_forwarded() => Some(b.host_key.clone()),
            _ => None,
        };
        let host = host_key.and_then(|k| {
            Some(HostInfo {
                fingerprint: fingerprint_of(&k)?,
                names: known_hosts::names_of(&known_hosts::path(), &k),
            })
        });
        if !limits::permits(&servers, &classified.kind, host.as_ref()) {
            self.log_unasked_refusal(
                conn,
                &title,
                t!(
                    "this key is limited to other servers",
                    "questa chiave è limitata ad altri server"
                ),
            );
            return vec![SSH_AGENT_FAILURE];
        }
        let forwarded = conn.forwarded();
        let scope = scope_of(&classified.kind, host.as_ref());
        // some requests are asked every time and remembered never
        let ask_reason = if forwarded {
            t!(
                "Forwarded connection (agent forwarding): it must be confirmed every time.",
                "Connessione inoltrata (agent forwarding): va confermata ogni volta."
            )
        } else if conn.binding_refused {
            t!(
                "The server behind this connection could not be verified, so the request may come from another computer: \
                 it must be confirmed every time.",
                "Non è stato possibile verificare il server di questa connessione, quindi la richiesta potrebbe arrivare \
                 da un altro computer: va confermata ogni volta."
            )
        } else if confirm_each_use {
            t!(
                "This key is set to ask for confirmation on every use.",
                "Questa chiave è impostata per chiedere conferma a ogni uso."
            )
        } else if scope.is_none() {
            t!(
                "There is no telling which server or use this signature is for: it must be confirmed every time.",
                "Non si può sapere per quale server o per quale uso sia la firma: va confermata ogni volta."
            )
        } else {
            ""
        };
        let always_ask = !ask_reason.is_empty();
        let summary = summarize(&classified.kind, host.as_ref());

        // a standing approval covers this key, this very login or kind of signature, this program (by content) and this
        // terminal session; it never covers a connection that is or may be forwarded, a key set to ask every time, or
        // what has no scope
        let exe = conn.exe_hash();
        let approved = !always_ask
            && self.with(|s| {
                s.approvals.retain(|a| !a.expired());
                s.approvals.iter().any(|a| {
                    a.fingerprint == fp
                        && Some(&a.scope) == scope.as_ref()
                        && a.process
                            .as_deref()
                            .map(|p| p == conn.path && exe.is_some() && a.exe == exe)
                            .unwrap_or(true)
                        && a.session.map(|x| x == conn.sid).unwrap_or(true)
                })
            });
        if !approved {
            let refused_lately = self.with(|s| {
                s.refusals.retain(|(_, _, at)| at.elapsed() < COOLDOWN);
                s.refusals
                    .iter()
                    .any(|(path, hash, _)| *path == conn.path && *hash == exe)
            });
            if refused_lately {
                self.log_unasked_refusal(
                    conn,
                    &title,
                    t!(
                        "recently refused for this program",
                        "rifiuto recente per questo programma"
                    ),
                );
                return vec![SSH_AGENT_FAILURE];
            }
            let request = SignRequest {
                key_title: title.clone(),
                fingerprint: fp.clone(),
                vault,
                what: classified.kind,
                host,
                forwarded,
                always_ask,
                ask_reason,
            };
            // the limit is checked and the request queued under one lock, so connections at once cannot overrun it
            let id = self.with(|s| {
                if s.pending.len() >= MAX_PENDING {
                    return None;
                }
                s.next_id += 1;
                let id = s.next_id;
                s.pending.push(Pending {
                    id,
                    kind: PendingKind::Sign(request),
                    process: conn.process.clone(),
                    process_path: conn.path.clone(),
                    pid: conn.pid,
                    exe_sha256: exe.map(|h| hex(&h)),
                });
                Some(id)
            });
            let Some(id) = id else {
                self.log_unasked_refusal(
                    conn,
                    &title,
                    t!("too many requests waiting", "troppe richieste in attesa"),
                );
                return vec![SSH_AGENT_FAILURE];
            };
            self.repaint();
            let deadline = Instant::now() + self.prompt_timeout();
            let decision = {
                let (m, cv) = &*self.inner;
                let mut g = m.lock().unwrap();
                while !g.decisions.contains_key(&id) && Instant::now() < deadline && g.unlocked {
                    g = cv.wait_timeout(g, Duration::from_millis(500)).unwrap().0;
                }
                g.pending.retain(|p| p.id != id);
                g.decisions.remove(&id)
            };
            match decision {
                // a yes to a request that must be asked every time is a yes to this one only
                Some(Some((duration, all_apps))) if !always_ask => {
                    if let Some(scope) = scope {
                        self.with(|s| {
                            s.approvals.push(Approval {
                                fingerprint: fp.clone(),
                                process: if all_apps { None } else { Some(conn.path.clone()) },
                                exe: if all_apps { None } else { exe },
                                session: if all_apps || s.model == AuthModel::Application {
                                    None
                                } else {
                                    Some(conn.sid)
                                },
                                scope,
                                since: Since::now(),
                                ttl: duration.ttl(),
                                until_lock: duration == ApprovalDuration::UntilLock,
                            })
                        });
                    }
                }
                Some(Some(_)) => {}
                // a no from the person: this program is not asked again for a while
                Some(None) => {
                    self.with(|s| s.refusals.push((conn.path.clone(), exe, Since::now())));
                    self.log(&conn.process, &title, outcome::REFUSED, &summary);
                    return vec![SSH_AGENT_FAILURE];
                }
                // no answer (the prompt ran out, or Scrigno locked): not a refusal, so the next try is asked again
                None => {
                    self.log(&conn.process, &title, outcome::UNANSWERED, &summary);
                    return vec![SSH_AGENT_FAILURE];
                }
            }
        }
        // signed outside the shared lock: an RSA signature takes a while, and the window and other connections wait
        // on that lock (the copy of the key is wiped when dropped)
        let key = self.with(|s| s.keys.iter().find(|k| k.blob == blob).map(|k| k.key.clone()));
        let res = key.map(|k| crate::ssh::keys::sign(&k, data, flags));
        match res {
            Some(Ok(sig)) => {
                self.log(&conn.process, &title, outcome::ALLOWED, &summary);
                let mut out = vec![SSH_AGENT_SIGN_RESPONSE];
                put_string(&mut out, &sig);
                out
            }
            other => {
                if let Some(Err(e)) = &other {
                    eprintln!(
                        "scrigno agent: {}",
                        tf!("signing failed: {e}", "firma non riuscita: {e}")
                    );
                }
                self.log(&conn.process, &title, outcome::SIGN_ERROR, &summary);
                vec![SSH_AGENT_FAILURE]
            }
        }
    }

    /// A refusal nobody was asked about. At most one line every ten seconds per program and reason: such requests cost
    /// nothing to repeat, and each line is saved into the vault, so they must neither push real lines out of the log
    /// nor keep the window rewriting the vault file.
    fn log_unasked_refusal(&self, conn: &Conn, key: &str, detail: &str) {
        const EVERY: Duration = Duration::from_secs(10);
        let first = self.with(|s| {
            s.unasked_logged.retain(|(_, _, at)| at.elapsed() < EVERY);
            let seen = s
                .unasked_logged
                .iter()
                .any(|(path, why, _)| *path == conn.path && why == detail);
            if !seen {
                s.unasked_logged
                    .push((conn.path.clone(), detail.to_string(), Since::now()));
            }
            !seen
        });
        if first {
            self.log(&conn.process, key, outcome::REFUSED, detail);
        }
    }

    fn log(&self, process: &str, key: &str, outcome: &str, detail: &str) {
        self.with(|s| {
            let entry = Activity {
                time: crate::time::now(),
                process: process.into(),
                key: key.into(),
                outcome: outcome.into(),
                detail: detail.into(),
            };
            s.activity.insert(0, entry.clone());
            s.activity.truncate(200);
            s.unsaved.push(entry);
        });
        self.repaint();
    }
}
