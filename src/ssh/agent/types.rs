//! What the agent holds and shows: offered keys, pending requests, activity, approvals.

use super::request::SignKind;
use crate::idle::Activity as Since;
use ssh_key::PrivateKey;
use std::time::Duration;

/// One line of the activity log (shared with the vault, which stores it).
pub use crate::vault::ActivityEntry as Activity;

pub struct AgentKey {
    pub item_id: String,
    pub title: String,
    pub vault: String,
    pub fingerprint: String,
    pub key: PrivateKey,
    pub blob: Vec<u8>,
    /// Ask before every use; never reuse an approval.
    pub confirm_each_use: bool,
    pub(super) servers: super::limits::Servers,
}

/// The server a request is for, as far as the agent can tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostInfo {
    /// `SHA256:...` of the server's host key.
    pub fingerprint: String,
    /// Names `known_hosts` lists for that key (empty when it has none, or only hashed ones).
    pub names: Vec<String>,
}

/// Everything the approval window shows about a signing request.
#[derive(Clone, Debug)]
pub struct SignRequest {
    pub key_title: String,
    pub fingerprint: String,
    pub vault: String,
    /// What the bytes to sign are.
    pub what: SignKind,
    pub host: Option<HostInfo>,
    /// The agent is reached through a forwarded connection from a remote machine.
    pub forwarded: bool,
    /// This request needs a yes every time (and nothing is remembered from it).
    pub always_ask: bool,
    /// Why, in words, when `always_ask`.
    pub ask_reason: &'static str,
}

impl SignRequest {
    /// The request in words, for the approval window and the activity log.
    pub fn summary(&self) -> String {
        summarize(&self.what, self.host.as_ref())
    }
}

pub(super) fn summarize(what: &SignKind, host: Option<&HostInfo>) -> String {
    match what {
        SignKind::Login { user, .. } => {
            // the fingerprint is what the server proved; a name is only what `known_hosts` says about that key, and any
            // program of the user can add a line to that file, so the name is shown as a hint, not as the identity
            let on = match host {
                Some(h) if !h.names.is_empty() => tf!(
                    "the server {} (name in known_hosts: {})",
                    "il server {} (nome in known_hosts: {})",
                    crate::vault::short_fp(&h.fingerprint),
                    h.names.join(", ")
                ),
                Some(h) => tf!(
                    "the server {} (not in known_hosts)",
                    "il server {} (non in known_hosts)",
                    crate::vault::short_fp(&h.fingerprint)
                ),
                None => t!("an unidentified server", "un server non identificato").to_string(),
            };
            tf!("sign-in as “{user}” on {on}", "accesso come «{user}» su {on}")
        }
        SignKind::Sshsig { namespace } if namespace == "git" => {
            t!("Git signature (commit or tag)", "firma Git (commit o tag)").to_string()
        }
        SignKind::Sshsig { namespace } => tf!("data signature, use “{namespace}”", "firma di dati, uso «{namespace}»"),
        SignKind::Other => t!(
            "unrecognised data: neither a sign-in nor a standard signature",
            "dati non riconosciuti: non sono né un accesso né una firma standard"
        )
        .to_string(),
    }
}

#[derive(Clone, Debug)]
pub enum PendingKind {
    Unlock,
    Sign(SignRequest),
}

#[derive(Clone, Debug)]
pub struct Pending {
    pub id: u64,
    pub kind: PendingKind,
    pub process: String,
    pub process_path: String,
    pub pid: i32,
    /// SHA-256 of the program on the other end, in hex, when it could be read.
    pub exe_sha256: Option<String>,
}

/// What a standing approval was given for, beyond the key, the program and the terminal session: the login (user and
/// server key) or the kind of signature the person was shown. An approval never stretches to a different one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    /// A login as `user` to the server whose host key has this fingerprint: verified through the session binding, or
    /// named in the signed data, which is then of no use on any other server.
    Login { user: String, host: String },
    /// A signature with this SSHSIG namespace (`git`, `file`, ...).
    Sshsig { namespace: String },
}

/// The scope a standing approval for this request would have, or `None` when there is none to give: unrecognised data, and
/// logins whose server could not be verified, are asked every time.
pub(super) fn scope_of(what: &SignKind, host: Option<&HostInfo>) -> Option<Scope> {
    match what {
        SignKind::Login { user, .. } => Some(Scope::Login {
            user: user.clone(),
            host: host?.fingerprint.clone(),
        }),
        SignKind::Sshsig { namespace } => Some(Scope::Sshsig {
            namespace: namespace.clone(),
        }),
        SignKind::Other => None,
    }
}

pub(super) struct Approval {
    pub(super) fingerprint: String,
    pub(super) process: Option<String>,
    /// SHA-256 of the program the approval was given to: a different program at the same path is not covered.
    pub(super) exe: Option<[u8; 32]>,
    /// Terminal session (Unix session id) the approval is tied to, when the model asks for it.
    pub(super) session: Option<i32>,
    /// The login or kind of signature it covers.
    pub(super) scope: Scope,
    /// When it was given, on a clock that keeps counting while the machine sleeps, and how long it lasts.
    pub(super) since: Since,
    pub(super) ttl: Option<Duration>,
    pub(super) until_lock: bool,
}

impl Approval {
    pub(super) fn expired(&self) -> bool {
        self.ttl.is_some_and(|ttl| self.since.elapsed() >= ttl)
    }
}
