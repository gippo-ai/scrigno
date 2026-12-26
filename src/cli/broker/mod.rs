//! What to ask the person, and what to answer on their behalf.
//!
//! The broker takes requests from the hub, reads the secrets they name, and either answers at once (a reference that
//! resolves to nothing, a request covered by a standing approval, a caller that was just refused) or queues them for the
//! approval window. It never touches the window or the socket, so all of its rules can be tested directly.
//!
//! Rules that matter:
//! - A request that names anything the command line may not see is refused whole, and no value leaves.
//! - A standing approval is for one item and field, one requesting program (path and SHA-256), one terminal
//!   session and the same stated purpose (the command it is for), and ends at lock or when it runs out.
//! - Something other than the real `scrigno` command speaking the protocol is asked every time.
//! - After a refusal, the same requesting program is refused for a short while without asking again, so a process
//!   cannot wear the person down with prompts.
//! - A request whose caller hung up is withdrawn from the window, so the person is never asked on behalf of no one, and
//!   counts as a refusal, so hanging up cannot be used to show prompt after prompt that nobody can say no to.

use super::hub::{Incoming, MAX_WAITING, PeerInfo, values};
use super::protocol::Code;
use super::resolve::{Resolved, resolve};
use crate::idle::Activity;
use crate::vault::{ActivityEntry, VaultData, outcome};
use std::collections::VecDeque;
use std::time::Duration;

/// How long a refusal keeps refusing the same requester.
pub const COOLDOWN: Duration = Duration::from_secs(30);

/// How long the person lets a requester keep reading what they just allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    Once,
    Minutes5,
    Minutes30,
    UntilLock,
}

impl Grant {
    pub const ALL: [Grant; 4] = [Grant::Once, Grant::Minutes5, Grant::Minutes30, Grant::UntilLock];

    pub fn label(self) -> &'static str {
        match self {
            Grant::Once => t!("just this once", "solo questa volta"),
            Grant::Minutes5 => t!("for 5 minutes", "per 5 minuti"),
            Grant::Minutes30 => t!("for 30 minutes", "per 30 minuti"),
            Grant::UntilLock => t!("until Scrigno locks", "fino al blocco di Scrigno"),
        }
    }

    fn ttl(self) -> Option<Duration> {
        match self {
            Grant::Once | Grant::UntilLock => None,
            Grant::Minutes5 => Some(Duration::from_secs(5 * 60)),
            Grant::Minutes30 => Some(Duration::from_secs(30 * 60)),
        }
    }
}

struct Waiting {
    incoming: Incoming,
    resolved: Vec<Resolved>,
}

struct Approval {
    item_id: String,
    field: String,
    requester_path: String,
    requester_exe: Option<[u8; 32]>,
    session: i32,
    /// The command the person saw: another command from the same program is asked again.
    purpose: String,
    since: Activity,
    ttl: Option<Duration>,
}

struct Refusal {
    requester_path: String,
    requester_exe: Option<[u8; 32]>,
    since: Activity,
}

/// One secret named in a prompt.
pub struct SecretLine {
    pub vault: String,
    pub item: String,
    pub field: String,
}

/// What the approval window shows.
pub struct Prompt<'a> {
    /// Which request this is: the window starts its wait over whenever it changes.
    pub serial: u64,
    pub peer: &'a PeerInfo,
    pub purpose: &'a str,
    pub secrets: Vec<SecretLine>,
}

#[derive(Default)]
pub struct Broker {
    waiting: VecDeque<Waiting>,
    approvals: Vec<Approval>,
    refusals: Vec<Refusal>,
    /// Requesters whose unresolved references were logged lately, so a flood of them cannot fill the log.
    unresolved_logged: Vec<(String, Option<[u8; 32]>, Activity)>,
}

fn chain_names(peer: &PeerInfo) -> String {
    let mut names = vec![crate::peer::display_name(&peer.path)];
    names.extend(peer.chain.iter().take(4).map(|(_, p)| crate::peer::display_name(p)));
    names.join(" ← ")
}

fn secrets_text(resolved: &[Resolved]) -> String {
    resolved
        .iter()
        .map(|r| format!("{} › {}", r.item_title, r.field))
        .collect::<Vec<_>>()
        .join(", ")
}

fn log(peer: &PeerInfo, key: String, outcome: &str, detail: &str) -> ActivityEntry {
    ActivityEntry {
        time: crate::time::now(),
        process: crate::peer::display_name(&peer.requester_path),
        key,
        outcome: outcome.into(),
        detail: format!("{detail} ({})", chain_names(peer)),
    }
}

impl Broker {
    /// Whether a request is waiting for the person.
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The request the window should show.
    pub fn front(&self) -> Option<Prompt<'_>> {
        let w = self.waiting.front()?;
        Some(Prompt {
            serial: w.incoming.serial,
            peer: &w.incoming.peer,
            purpose: &w.incoming.question.purpose,
            secrets: w
                .resolved
                .iter()
                .map(|r| SecretLine {
                    vault: r.vault_name.clone(),
                    item: r.item_title.clone(),
                    field: r.field.clone(),
                })
                .collect(),
        })
    }

    fn covered(&self, r: &Resolved, peer: &PeerInfo, purpose: &str) -> bool {
        // only the real command can hold a standing approval, and only when the requester could be identified
        peer.is_scrigno
            && peer.requester_exe.is_some()
            && self.approvals.iter().any(|a| {
                a.item_id == r.item_id
                    && a.field == r.field
                    && a.requester_exe == peer.requester_exe
                    && a.requester_path == peer.requester_path
                    && a.session == peer.session
                    && a.purpose == purpose
                    && a.ttl.is_none_or(|ttl| a.since.elapsed() < ttl)
            })
    }

    fn recently_refused(&self, peer: &PeerInfo) -> bool {
        self.refusals.iter().any(|f| {
            f.requester_path == peer.requester_path
                && f.requester_exe == peer.requester_exe
                && f.since.elapsed() < COOLDOWN
        })
    }

    /// Whether a request nobody was asked about (an unresolved reference) gets a log line. At most
    /// one every ten seconds per requester: these cost nothing to produce, and the log keeps only so many lines, so they
    /// must not push real ones out.
    fn may_log_unresolved(&mut self, peer: &PeerInfo) -> bool {
        const EVERY: Duration = Duration::from_secs(10);
        self.unresolved_logged.retain(|(_, _, at)| at.elapsed() < EVERY);
        let seen = self
            .unresolved_logged
            .iter()
            .any(|(path, exe, _)| *path == peer.requester_path && *exe == peer.requester_exe);
        if !seen {
            self.unresolved_logged
                .push((peer.requester_path.clone(), peer.requester_exe, Activity::now()));
        }
        !seen
    }

    /// Handle new requests against the unlocked vault. Returns what to record in the activity log.
    pub fn intake(&mut self, incoming: Vec<Incoming>, data: &VaultData) -> Vec<ActivityEntry> {
        let mut lines = self.expire();
        for inc in incoming {
            if inc.is_gone() {
                // hung up before the window could even show it
                continue;
            }
            if self.recently_refused(&inc.peer) {
                lines.push(log(
                    &inc.peer,
                    "—".into(),
                    outcome::REFUSED,
                    t!(
                        "recently refused for this program",
                        "rifiuto recente per questo programma"
                    ),
                ));
                inc.fail(
                    Code::Denied,
                    t!(
                        "refused a moment ago: try again in a few seconds",
                        "rifiutato da poco: riprova tra qualche secondo"
                    ),
                );
                continue;
            }
            let resolved: Result<Vec<Resolved>, _> = inc.question.refs.iter().map(|r| resolve(data, r)).collect();
            let resolved = match resolved {
                Ok(r) => r,
                Err(e) => {
                    if self.may_log_unresolved(&inc.peer) {
                        lines.push(log(&inc.peer, "—".into(), outcome::REFUSED, e.message()));
                    }
                    inc.fail(Code::NotFound, e.message());
                    continue;
                }
            };
            if resolved
                .iter()
                .all(|r| self.covered(r, &inc.peer, &inc.question.purpose))
            {
                lines.push(log(
                    &inc.peer,
                    secrets_text(&resolved),
                    outcome::ALLOWED,
                    t!("already approved", "già approvata"),
                ));
                inc.answer(values(resolved.into_iter().map(|r| r.value).collect()));
            } else if self.waiting.len() >= MAX_WAITING {
                inc.fail(
                    Code::Busy,
                    t!(
                        "too many requests waiting: try again shortly",
                        "troppe richieste in attesa: riprova tra poco"
                    ),
                );
            } else {
                self.waiting.push_back(Waiting {
                    incoming: inc,
                    resolved,
                });
            }
        }
        lines
    }

    /// The person's answer to the request on screen: `Some(how long)` to allow, `None` to refuse.
    pub fn decide(&mut self, grant: Option<Grant>) -> Vec<ActivityEntry> {
        let Some(w) = self.waiting.pop_front() else {
            return vec![];
        };
        let peer = w.incoming.peer.clone();
        let text = secrets_text(&w.resolved);
        match grant {
            Some(grant) => {
                // only the real command is trusted with more than one use
                let grant = if peer.is_scrigno { grant } else { Grant::Once };
                if grant != Grant::Once {
                    for r in &w.resolved {
                        self.approvals.push(Approval {
                            item_id: r.item_id.clone(),
                            field: r.field.clone(),
                            requester_path: peer.requester_path.clone(),
                            requester_exe: peer.requester_exe,
                            session: peer.session,
                            purpose: w.incoming.question.purpose.clone(),
                            since: Activity::now(),
                            ttl: grant.ttl(),
                        });
                    }
                }
                let line = log(&peer, text, outcome::ALLOWED, grant.label());
                w.incoming
                    .answer(values(w.resolved.into_iter().map(|r| r.value).collect()));
                vec![line]
            }
            None => {
                self.refusals.push(Refusal {
                    requester_path: peer.requester_path.clone(),
                    requester_exe: peer.requester_exe,
                    since: Activity::now(),
                });
                let line = log(
                    &peer,
                    text,
                    outcome::REFUSED,
                    t!("denied by the person", "negata dalla persona"),
                );
                w.incoming
                    .fail(Code::Denied, t!("request refused", "richiesta rifiutata"));
                vec![line]
            }
        }
    }

    /// Drop what has run out: waiting requests past their deadline or whose caller hung up, approvals past their time, old
    /// refusals. Returns what to record about the requests dropped.
    pub fn expire(&mut self) -> Vec<ActivityEntry> {
        let now = std::time::Instant::now();
        let mut lines = Vec::new();
        let mut kept = VecDeque::with_capacity(self.waiting.len());
        for w in std::mem::take(&mut self.waiting) {
            let why = if w.incoming.deadline <= now {
                // ran out of time: the person was asked and did not answer, which is not a refusal
                t!("no answer in time", "nessuna risposta in tempo")
            } else if w.incoming.is_gone() {
                // counts as a refusal: otherwise a program could show a prompt, hang up before it can be answered and
                // show the next one, over and over, with the person unable to say no
                self.refusals.push(Refusal {
                    requester_path: w.incoming.peer.requester_path.clone(),
                    requester_exe: w.incoming.peer.requester_exe,
                    since: Activity::now(),
                });
                t!("the program stopped waiting", "il programma ha smesso di aspettare")
            } else {
                kept.push_back(w);
                continue;
            };
            lines.push(log(
                &w.incoming.peer,
                secrets_text(&w.resolved),
                outcome::UNANSWERED,
                why,
            ));
        }
        self.waiting = kept;
        self.approvals
            .retain(|a| a.ttl.is_none_or(|ttl| a.since.elapsed() < ttl));
        self.refusals.retain(|f| f.since.elapsed() < COOLDOWN);
        lines
    }

    /// The vault was locked: answer everything waiting with "locked" and forget every approval and refusal.
    pub fn lock(&mut self) {
        for w in self.waiting.drain(..) {
            w.incoming
                .fail(Code::Locked, t!("Scrigno was locked", "Scrigno è stato bloccato"));
        }
        self.approvals.clear();
        self.refusals.clear();
    }
}

#[cfg(test)]
mod tests;
