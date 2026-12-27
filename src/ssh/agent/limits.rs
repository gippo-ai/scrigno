//! Keys that may be used on some servers only.
//!
//! The rule is on the server's key, which the session proves, never on its name. What cannot be tied to one of those
//! servers is refused without asking: a person in a hurry would say yes.

use super::request::SignKind;
use super::types::HostInfo;
use crate::vault::SshServer;

/// The fingerprints of the servers a key is for; `None` for any server and any use.
pub(super) type Servers = Option<Vec<String>>;

pub(super) fn of(servers: &[SshServer]) -> Servers {
    (!servers.is_empty()).then(|| servers.iter().map(|s| s.fingerprint.clone()).collect())
}

/// The limit of a key that is in two items: what both allow.
pub(super) fn both(a: Servers, b: Servers) -> Servers {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.into_iter().filter(|f| b.contains(f)).collect()),
        (a, b) => a.or(b),
    }
}

pub(super) fn covers(servers: &Servers, fingerprint: &str) -> bool {
    servers.as_ref().is_none_or(|all| all.iter().any(|f| f == fingerprint))
}

/// Whether a key with this limit may sign this. A login counts for the server it is tied to, by the session or by being
/// named in what is signed (on a forwarded connection only the second is believed); any other signature could be used anywhere.
pub(super) fn permits(servers: &Servers, what: &SignKind, host: Option<&HostInfo>) -> bool {
    match (servers, what, host) {
        (None, ..) => true,
        (Some(_), SignKind::Login { .. }, Some(host)) => covers(servers, &host.fingerprint),
        _ => false,
    }
}
