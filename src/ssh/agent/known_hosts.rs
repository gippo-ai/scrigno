//! What `~/.ssh/known_hosts` says: the names of a server key, and the keys of a server name.
//!
//! Any program of the user can write to that file. A name read from it is a hint and is shown as one; a key looked up by
//! name is kept only after the person has seen and chosen it.

use super::request::{fingerprint_of, text};
use crate::vault::SshServer;
use ssh_encoding::Encode;
use ssh_key::known_hosts::{Entry, HostPatterns, KnownHosts};
use std::path::{Path, PathBuf};

/// The most of the file that is read: a bigger one is not a normal one.
const MAX: u64 = 8 * 1024 * 1024;

pub(super) fn path() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".ssh").join("known_hosts")
}

/// Each line that ties names to a server's own key, with the key in wire format. Unreadable lines are skipped, and so are
/// those with a marker (`@revoked`, `@cert-authority`).
fn entries(path: &Path) -> Vec<(Entry, Vec<u8>)> {
    use std::io::Read;
    let mut input = String::new();
    let Ok(file) = std::fs::File::open(path) else {
        return vec![];
    };
    if file.take(MAX).read_to_string(&mut input).is_err() {
        return vec![];
    }
    KnownHosts::new(&input)
        .filter_map(Result::ok)
        .filter(|e| e.marker().is_none())
        .filter_map(|e| {
            let mut blob = Vec::new();
            e.public_key().key_data().encode(&mut blob).ok()?;
            Some((e, blob))
        })
        .collect()
}

/// Host names listed for this key. Hashed entries (`|1|...`) and negations cannot or should not be shown, and are left out.
pub(super) fn names_of(path: &Path, host_key: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    for (entry, blob) in entries(path) {
        if blob != host_key {
            continue;
        }
        if let HostPatterns::Patterns(patterns) = entry.host_patterns() {
            names.extend(
                patterns
                    .iter()
                    .filter(|p| !p.starts_with('!'))
                    .map(|p| text(p.as_bytes())),
            );
        }
    }
    names.sort();
    names.dedup();
    names.truncate(5);
    names
}

/// Whether a line is about `name`, in clear or hashed. A pattern with `*` or `?` stands for many servers, so it is not
/// taken for one of them.
fn is_about(patterns: &HostPatterns, name: &str) -> bool {
    match patterns {
        HostPatterns::Patterns(all) => all.iter().any(|p| p.eq_ignore_ascii_case(name)),
        HostPatterns::HashedName { salt, hash } => {
            use hmac::{Hmac, KeyInit, Mac};
            // OpenSSH hashes the name in lower case
            Hmac::<sha1::Sha1>::new_from_slice(salt).is_ok_and(|mut mac| {
                mac.update(name.to_lowercase().as_bytes());
                mac.verify_slice(hash).is_ok()
            })
        }
    }
}

/// The servers a person means by `typed`: a fingerprint (`SHA256:...`) as it is, or every key `known_hosts` has for that
/// name (`example.com`, or `[example.com]:2222` when the port is another).
pub fn servers_named(typed: &str) -> Result<Vec<SshServer>, String> {
    servers_in(&path(), typed)
}

fn servers_in(path: &Path, typed: &str) -> Result<Vec<SshServer>, String> {
    let typed = typed.trim();
    if typed.starts_with("SHA256:") {
        let fingerprint = typed.parse::<ssh_key::Fingerprint>().map_err(|_| {
            t!(
                "This is not a whole fingerprint: it is SHA256: and 43 characters",
                "Questa non è un'impronta intera: è SHA256: seguito da 43 caratteri"
            )
        })?;
        return Ok(vec![SshServer {
            name: String::new(),
            fingerprint: fingerprint.to_string(),
        }]);
    }
    let mut found: Vec<SshServer> = Vec::new();
    for (entry, blob) in entries(path) {
        if let Some(fingerprint) = fingerprint_of(&blob).filter(|_| is_about(entry.host_patterns(), typed))
            && found.iter().all(|s| s.fingerprint != fingerprint)
        {
            found.push(SshServer {
                name: text(typed.as_bytes()),
                fingerprint,
            });
        }
    }
    if found.is_empty() {
        return Err(t!(
            "This server is not in ~/.ssh/known_hosts: connect to it once with ssh, or type its SHA256 fingerprint",
            "Questo server non è in ~/.ssh/known_hosts: collegati una volta con ssh, oppure scrivi la sua impronta SHA256"
        )
        .into());
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::super::request::tests::key;
    use super::*;
    use ssh_key::PrivateKey;

    #[test]
    fn known_hosts_names_are_found_by_key() {
        let (host, host_blob) = key();
        let (other, _) = key();
        let line = |names: &str, k: &PrivateKey| format!("{names} {}\n", k.public_key().to_openssh().unwrap());
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/known-hosts-test/names");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        std::fs::write(
            &path,
            format!(
                "# a comment\n{}{}{}garbage line\n@revoked old.example {}\n{}",
                line("git.example,10.0.0.5", &host),
                line("other.example", &other),
                line("|1|c2FsdA==|aGFzaA==", &host),
                host.public_key().to_openssh().unwrap(),
                line("!excluded.example,second.example", &host),
            ),
        )
        .unwrap();
        assert_eq!(
            names_of(&path, &host_blob),
            vec!["10.0.0.5", "git.example", "second.example"]
        );
        assert!(names_of(&dir.join("missing"), &host_blob).is_empty());
    }

    #[test]
    fn a_server_is_found_by_name_in_clear_or_hashed_and_by_fingerprint() {
        let (first, first_blob) = key();
        let (second, second_blob) = key();
        let (other, _) = key();
        let public = |k: &PrivateKey| k.public_key().to_openssh().unwrap();
        // the hash OpenSSH makes of a name (`ssh-keygen -H`)
        use base64::{Engine, engine::general_purpose::STANDARD};
        use hmac::{Hmac, KeyInit, Mac};
        let mut mac = Hmac::<sha1::Sha1>::new_from_slice(b"salt-of-20-bytes-ok!").unwrap();
        mac.update(b"git.example");
        let hashed = format!(
            "|1|{}|{}",
            STANDARD.encode(b"salt-of-20-bytes-ok!"),
            STANDARD.encode(mac.finalize().into_bytes())
        );
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/known-hosts-test/servers");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        let text = format!(
            "Git.example,10.0.0.5 {}\n{hashed} {}\n*.example {}\n@revoked git.example {}\n",
            public(&first),
            public(&second),
            public(&other),
            public(&other)
        );
        std::fs::write(&path, text).unwrap();
        let prints = |typed: &str| -> Vec<String> {
            let found = servers_in(&path, typed).unwrap();
            found.into_iter().map(|s| s.fingerprint.clone()).collect()
        };
        let both = [
            fingerprint_of(&first_blob).unwrap(),
            fingerprint_of(&second_blob).unwrap(),
        ];
        assert_eq!(prints(" git.example "), both);
        assert_eq!(prints("10.0.0.5"), both[..1]);
        assert_eq!(prints(&both[1]), both[1..], "a fingerprint stands for itself");
        for nothing in ["other.example", "*", "", "SHA256:short", "example"] {
            assert!(servers_in(&path, nothing).is_err(), "{nothing}");
        }
    }
}
