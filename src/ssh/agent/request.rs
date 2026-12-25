//! What a signing request is really asking for, and which server a connection talks to.
//!
//! The agent signs whatever bytes a client sends, so the approval prompt has to say what those bytes are.
//! Two shapes cover what OpenSSH and Git send: a login (SSH user authentication, a fixed layout that names the
//! user and, in its newer form, the server's host key) and an SSHSIG (`ssh-keygen -Y sign`, Git commit signing).
//! Anything else is reported as such. The `session-bind@openssh.com` extension adds the server's host key and
//! whether the connection is an agent forwarded to a remote machine; its signature is checked before it is
//! believed, because a lying client could otherwise name a server it is not talking to.

use super::protocol::Reader;
use signature::Verifier;
use ssh_encoding::Encode;
use ssh_key::public::KeyData;
use ssh_key::{HashAlg, PublicKey, Signature};
use std::path::Path;

/// SSH_MSG_USERAUTH_REQUEST.
const MSG_USERAUTH_REQUEST: u8 = 50;
const SSHSIG_MAGIC: &[u8] = b"SSHSIG";
const METHOD_PUBLICKEY: &[u8] = b"publickey";
/// OpenSSH 8.9+: like `publickey`, with the server's host key appended to the signed data.
const METHOD_HOSTBOUND: &[u8] = b"publickey-hostbound-v00@openssh.com";
/// Name of the agent extension that binds a connection to a server host key.
pub(super) const SESSION_BIND: &str = "session-bind@openssh.com";
/// The most of `known_hosts` that is read: a bigger file is not a normal one.
const KNOWN_HOSTS_MAX: u64 = 8 * 1024 * 1024;

/// What the bytes to sign are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignKind {
    /// SSH user authentication: the client is logging in as `user`. `host_key` is the server's key blob when the
    /// client used the host-bound method and put it into the signed data.
    Login { user: String, host_key: Option<Vec<u8>> },
    /// An SSHSIG signature (Git commits and tags, `ssh-keygen -Y sign`); `namespace` names the use ("git", "file").
    Sshsig { namespace: String },
    /// Neither: not a login and not a known signature format.
    Other,
}

/// A classified request and the session it belongs to, when it says so.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Classified {
    pub kind: SignKind,
    pub session_id: Option<Vec<u8>>,
}

/// Read what `data` is. `requested_key` is the key blob the client asked to sign with: a login that names
/// a different key inside its own data is not a login for this key, and is reported as `Other`.
pub(super) fn classify(data: &[u8], requested_key: &[u8]) -> Classified {
    let other = || Classified {
        kind: SignKind::Other,
        session_id: None,
    };
    if data.starts_with(SSHSIG_MAGIC) {
        return match sshsig_namespace(&data[SSHSIG_MAGIC.len()..]) {
            Some(namespace) => Classified {
                kind: SignKind::Sshsig { namespace },
                session_id: None,
            },
            None => other(),
        };
    }
    login(data, requested_key).unwrap_or_else(other)
}

fn sshsig_namespace(rest: &[u8]) -> Option<String> {
    // string namespace, string reserved, string hash algorithm, string hash
    let mut r = Reader::new(rest);
    let namespace = r.string()?;
    r.string()?;
    r.string()?;
    r.string()?;
    r.is_empty().then(|| text(&namespace))
}

fn login(data: &[u8], requested_key: &[u8]) -> Option<Classified> {
    // string session id, byte 50, string user, string "ssh-connection", string method, bool 1,
    // string algorithm, string public key [, string host key for the host-bound method]
    let mut r = Reader::new(data);
    let session_id = r.string()?;
    if r.u8()? != MSG_USERAUTH_REQUEST {
        return None;
    }
    let user = r.string()?;
    if r.string()? != b"ssh-connection" {
        return None;
    }
    let method = r.string()?;
    if r.u8()? != 1 {
        return None;
    }
    r.string()?;
    if r.string()? != requested_key {
        return None;
    }
    let host_key = match method.as_slice() {
        m if m == METHOD_PUBLICKEY => None,
        m if m == METHOD_HOSTBOUND => Some(r.string()?),
        _ => return None,
    };
    r.is_empty().then(|| Classified {
        kind: SignKind::Login {
            user: text(&user),
            host_key,
        },
        session_id: Some(session_id),
    })
}

/// Text from the wire for display: invalid UTF-8 is replaced, and control characters (a newline in a "user
/// name" could fake a second line in the approval window) become a visible placeholder.
fn text(bytes: &[u8]) -> String {
    crate::textsafe::short(&String::from_utf8_lossy(bytes), 200)
}

/// A connection tied to a server by `session-bind@openssh.com`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Binding {
    pub session_id: Vec<u8>,
    /// The server's host key, wire format.
    pub host_key: Vec<u8>,
    /// `SHA256:...` of the host key.
    pub fingerprint: String,
    /// The agent is reached through an agent-forwarding channel from a remote machine.
    pub forwarded: bool,
}

/// The key in a host key blob. A server with a certificate sends that instead of its bare key: the session is signed by
/// the key inside it, whose fingerprint is also the one OpenSSH shows.
fn host_key_data(blob: &[u8]) -> Option<KeyData> {
    let key = KeyData::from(PublicKey::from_bytes(blob).ok()?);
    Some(match key.certificate() {
        Some(certificate) => certificate.public_key().clone(),
        None => key,
    })
}

/// Parse the body of a `session-bind@openssh.com` request (after the extension name) and verify it:
/// the server's host key must really have signed the session identifier.
pub(super) fn parse_session_bind(r: &mut Reader) -> Option<Binding> {
    let host_key = r.string()?;
    let session_id = r.string()?;
    let signature = r.string()?;
    let forwarded = r.u8()? != 0;
    if !r.is_empty() {
        return None;
    }
    let key = host_key_data(&host_key)?;
    let sig = Signature::try_from(signature.as_slice()).ok()?;
    key.verify(&session_id, &sig).ok()?;
    Some(Binding {
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        session_id,
        host_key,
        forwarded,
    })
}

/// `SHA256:...` of a host key blob, when it parses.
pub(super) fn fingerprint_of(host_key: &[u8]) -> Option<String> {
    Some(host_key_data(host_key)?.fingerprint(HashAlg::Sha256).to_string())
}

/// Host names `known_hosts` lists for this key. Hashed entries (`|1|...`), markers (`@revoked`,
/// `@cert-authority`) and negations cannot or should not be shown, and are left out; unreadable lines are skipped.
pub(super) fn known_host_names(path: &Path, host_key: &[u8]) -> Vec<String> {
    use ssh_key::known_hosts::{HostPatterns, KnownHosts};
    use std::io::Read;
    let mut input = String::new();
    let Ok(file) = std::fs::File::open(path) else {
        return vec![];
    };
    if file.take(KNOWN_HOSTS_MAX).read_to_string(&mut input).is_err() {
        return vec![];
    }
    let mut names = Vec::new();
    for entry in KnownHosts::new(&input).filter_map(Result::ok) {
        if entry.marker().is_some() {
            continue;
        }
        let mut blob = Vec::new();
        if entry.public_key().key_data().encode(&mut blob).is_err() || blob != host_key {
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

#[cfg(test)]
pub(in crate::ssh::agent) mod tests {
    use super::super::protocol::put_string;
    use super::*;
    use proptest::prelude::*;
    use ssh_key::{Algorithm, PrivateKey};

    pub(in crate::ssh::agent) fn key() -> (PrivateKey, Vec<u8>) {
        let k = PrivateKey::random(
            &mut ssh_key::rand_core::UnwrapErr(getrandom::SysRng),
            Algorithm::Ed25519,
        )
        .unwrap();
        let mut blob = Vec::new();
        k.public_key().key_data().encode(&mut blob).unwrap();
        (k, blob)
    }

    /// The bytes OpenSSH signs to log in.
    pub(in crate::ssh::agent) fn userauth(
        session_id: &[u8],
        user: &str,
        method: &[u8],
        key_blob: &[u8],
        host_key: Option<&[u8]>,
    ) -> Vec<u8> {
        let mut d = Vec::new();
        put_string(&mut d, session_id);
        d.push(MSG_USERAUTH_REQUEST);
        put_string(&mut d, user.as_bytes());
        put_string(&mut d, b"ssh-connection");
        put_string(&mut d, method);
        d.push(1);
        put_string(&mut d, b"ssh-ed25519");
        put_string(&mut d, key_blob);
        if let Some(h) = host_key {
            put_string(&mut d, h);
        }
        d
    }

    pub(in crate::ssh::agent) fn sshsig(namespace: &str) -> Vec<u8> {
        let mut d = SSHSIG_MAGIC.to_vec();
        put_string(&mut d, namespace.as_bytes());
        put_string(&mut d, b"");
        put_string(&mut d, b"sha512");
        put_string(&mut d, &[7u8; 64]);
        d
    }

    #[test]
    fn a_plain_login_names_the_user() {
        let (_, blob) = key();
        let c = classify(&userauth(&[1; 32], "anna", METHOD_PUBLICKEY, &blob, None), &blob);
        assert_eq!(
            c.kind,
            SignKind::Login {
                user: "anna".into(),
                host_key: None
            }
        );
        assert_eq!(c.session_id, Some(vec![1; 32]));
    }

    #[test]
    fn a_host_bound_login_carries_the_server_key() {
        let (_, blob) = key();
        let (_, host) = key();
        let c = classify(&userauth(&[1; 32], "root", METHOD_HOSTBOUND, &blob, Some(&host)), &blob);
        assert_eq!(
            c.kind,
            SignKind::Login {
                user: "root".into(),
                host_key: Some(host)
            }
        );
    }

    #[test]
    fn a_login_for_another_key_or_with_extra_bytes_is_not_trusted() {
        let (_, blob) = key();
        let (_, other) = key();
        // the data names a different key than the one the client asked to sign with
        assert_eq!(
            classify(&userauth(&[1; 32], "a", METHOD_PUBLICKEY, &other, None), &blob).kind,
            SignKind::Other
        );
        // trailing bytes, an unknown method, and a host-bound login missing its host key
        let mut extra = userauth(&[1; 32], "a", METHOD_PUBLICKEY, &blob, None);
        extra.push(0);
        assert_eq!(classify(&extra, &blob).kind, SignKind::Other);
        assert_eq!(
            classify(&userauth(&[1; 32], "a", b"password", &blob, None), &blob).kind,
            SignKind::Other
        );
        assert_eq!(
            classify(&userauth(&[1; 32], "a", METHOD_HOSTBOUND, &blob, None), &blob).kind,
            SignKind::Other
        );
    }

    #[test]
    fn git_and_file_signatures_name_their_namespace() {
        let (_, blob) = key();
        let c = classify(&sshsig("git"), &blob);
        assert_eq!(
            c.kind,
            SignKind::Sshsig {
                namespace: "git".into()
            }
        );
        assert_eq!(c.session_id, None);
        let mut broken = sshsig("git");
        broken.truncate(broken.len() - 3);
        assert_eq!(classify(&broken, &blob).kind, SignKind::Other);
    }

    #[test]
    fn display_text_cannot_forge_lines() {
        let (_, blob) = key();
        let c = classify(
            &userauth(&[1; 32], "anna\nHost: banca.example", METHOD_PUBLICKEY, &blob, None),
            &blob,
        );
        let SignKind::Login { user, .. } = c.kind else {
            panic!("not a login")
        };
        assert!(!user.contains('\n'));
        assert!(
            text(&[b'a'; 1000]).contains("1000"),
            "a cut name says so, with its length"
        );
    }

    /// A `session-bind@openssh.com` body, signed by `host` over `session_id` as a server would have.
    pub(in crate::ssh::agent) fn bind_body(host: &PrivateKey, session_id: &[u8], forwarded: bool) -> Vec<u8> {
        use signature::Signer;
        let mut host_blob = Vec::new();
        host.public_key().key_data().encode(&mut host_blob).unwrap();
        let sig: Signature = host.try_sign(session_id).unwrap();
        let mut sig_blob = Vec::new();
        sig.encode(&mut sig_blob).unwrap();
        let mut b = Vec::new();
        put_string(&mut b, &host_blob);
        put_string(&mut b, session_id);
        put_string(&mut b, &sig_blob);
        b.push(forwarded as u8);
        b
    }

    #[test]
    fn a_genuine_binding_is_accepted() {
        let (host, host_blob) = key();
        let body = bind_body(&host, &[9; 32], true);
        let b = parse_session_bind(&mut Reader::new(&body)).unwrap();
        assert_eq!(b.session_id, vec![9; 32]);
        assert_eq!(b.host_key, host_blob);
        assert!(b.forwarded);
        assert!(b.fingerprint.starts_with("SHA256:"));
        assert_eq!(fingerprint_of(&host_blob), Some(b.fingerprint));
    }

    #[test]
    fn a_binding_is_verified_for_every_kind_of_host_key_sshd_makes() {
        use ssh_key::EcdsaCurve::{NistP256, NistP384, NistP521};
        for algorithm in [
            Algorithm::Ed25519,
            Algorithm::Rsa {
                hash: Some(HashAlg::Sha512),
            },
            Algorithm::Ecdsa { curve: NistP256 },
            Algorithm::Ecdsa { curve: NistP384 },
            Algorithm::Ecdsa { curve: NistP521 },
        ] {
            let mut rng = ssh_key::rand_core::UnwrapErr(getrandom::SysRng);
            let host = PrivateKey::random(&mut rng, algorithm.clone())
                .unwrap_or_else(|e| panic!("no support for {algorithm}: {e}"));
            let mut body = bind_body(&host, &[9; 32], true);
            let binding = parse_session_bind(&mut Reader::new(&body));
            assert!(binding.is_some_and(|b| b.forwarded), "{algorithm}");
            // and it is a check, not a nod: another session id does not pass
            let at = body.windows(32).position(|w| w == [9u8; 32]).unwrap();
            body[at] ^= 1;
            assert!(parse_session_bind(&mut Reader::new(&body)).is_none(), "{algorithm}");
        }
    }

    #[test]
    fn a_binding_the_server_did_not_sign_is_refused() {
        let (host, _) = key();
        let (imposter, _) = key();
        // another key signed the session id
        let mut forged = bind_body(&imposter, &[9; 32], false);
        let honest = bind_body(&host, &[9; 32], false);
        // swap in the real server's key blob in front of the imposter's signature
        let n = 4 + u32::from_be_bytes(forged[..4].try_into().unwrap()) as usize;
        let m = 4 + u32::from_be_bytes(honest[..4].try_into().unwrap()) as usize;
        forged.splice(..n, honest[..m].iter().copied());
        assert!(parse_session_bind(&mut Reader::new(&forged)).is_none());
        // the session id was changed after signing
        let mut body = bind_body(&host, &[9; 32], false);
        let at = body.windows(32).position(|w| w == [9u8; 32]).unwrap();
        body[at] ^= 1;
        assert!(parse_session_bind(&mut Reader::new(&body)).is_none());
        // trailing bytes
        let mut body = bind_body(&host, &[9; 32], false);
        body.push(0);
        assert!(parse_session_bind(&mut Reader::new(&body)).is_none());
    }

    #[test]
    fn known_hosts_names_are_found_by_key() {
        let (host, host_blob) = key();
        let (other, _) = key();
        let line = |names: &str, k: &PrivateKey| format!("{names} {}\n", k.public_key().to_openssh().unwrap());
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/known-hosts-test");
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
            known_host_names(&path, &host_blob),
            vec!["10.0.0.5", "git.example", "second.example"]
        );
        assert!(known_host_names(&dir.join("missing"), &host_blob).is_empty());
    }

    proptest! {
        #[test]
        fn classify_never_panics(data in prop::collection::vec(any::<u8>(), 0..400), key in prop::collection::vec(any::<u8>(), 0..64)) {
            let _ = classify(&data, &key);
        }

        #[test]
        fn session_bind_never_panics(body in prop::collection::vec(any::<u8>(), 0..400)) {
            let _ = parse_session_bind(&mut Reader::new(&body));
        }
    }
}
