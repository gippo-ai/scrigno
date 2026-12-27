//! How the agent decides, driven through its own message handler with a stand-in for the person.

use super::super::protocol::{
    SSH_AGENT_FAILURE, SSH_AGENT_IDENTITIES_ANSWER, SSH_AGENT_SIGN_RESPONSE, SSH_AGENT_SUCCESS,
    SSH_AGENTC_REQUEST_IDENTITIES, put_string,
};
use super::super::request::tests::{bind_body, key as new_key, userauth};
use super::super::request::{SESSION_BIND, SignKind, fingerprint_of};
use super::super::server::Conn;
use super::*;
use crate::vault::{AuthModel, KeyGenType};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// An unlocked agent offering one key of this kind.
pub(super) fn agent_with(kind: KeyGenType, confirm_each_use: bool) -> (Agent, Vec<u8>) {
    let d = vault_with_key(kind, confirm_each_use);
    let keys = select_keys(&d, &default_config(&d));
    let blob = keys[0].blob.clone();
    let agent = Agent::default();
    agent.set_unlocked(true, keys);
    (agent, blob)
}

fn vault_with_key(kind: KeyGenType, confirm_each_use: bool) -> VaultData {
    let mut d = VaultData::new("t");
    let v = d.vaults[0].id.clone();
    let mut i = Item::new(Category::SshKey, &v);
    i.title = "chiave".into();
    let mut ssh = crate::ssh::keys::generate(kind, 2048, "chiave").unwrap();
    ssh.confirm_each_use = confirm_each_use;
    i.ssh = Some(ssh);
    d.items.push(i);
    d
}

/// The bytes `ssh-keygen -Y sign` (and Git) send: an SSHSIG over a hash, with this namespace.
pub(super) fn sshsig(namespace: &str) -> Vec<u8> {
    let mut data = b"SSHSIG".to_vec();
    put_string(&mut data, namespace.as_bytes());
    put_string(&mut data, b"");
    put_string(&mut data, b"sha512");
    put_string(&mut data, &[1u8; 64]);
    data
}

pub(super) fn sign_msg(blob: &[u8], data: &[u8], flags: u32) -> Vec<u8> {
    let mut m = vec![13u8];
    put_string(&mut m, blob);
    put_string(&mut m, data);
    m.extend_from_slice(&flags.to_be_bytes());
    m
}

/// Stands in for the person: answers the next request that shows up, and reports what it was.
pub(super) struct Person {
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<Option<Pending>>,
}

impl Person {
    pub(super) fn answers(agent: &Agent, approve: bool, how_long: ApprovalDuration, all_apps: bool) -> Person {
        let (a, stop) = (agent.clone(), Arc::new(AtomicBool::new(false)));
        let stop2 = stop.clone();
        let thread = std::thread::spawn(move || {
            while !stop2.load(Ordering::SeqCst) {
                if let Some(p) = a.with(|s| s.pending.first().cloned()) {
                    a.decide(p.id, approve, how_long, all_apps);
                    return Some(p);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            None
        });
        Person { stop, thread }
    }

    /// The request that was asked about, or None if nobody was asked.
    pub(super) fn asked(self) -> Option<Pending> {
        self.stop.store(true, Ordering::SeqCst);
        self.thread.join().unwrap()
    }
}

pub(super) fn approves(agent: &Agent) -> Person {
    Person::answers(agent, true, ApprovalDuration::UntilLock, false)
}

/// Declines anything it is asked: used where the agent must not ask at all.
pub(super) fn declines(agent: &Agent) -> Person {
    Person::answers(agent, false, ApprovalDuration::UntilLock, false)
}

pub(super) fn sign_request(p: &Pending) -> &SignRequest {
    match &p.kind {
        PendingKind::Sign(r) => r,
        other => panic!("not a signing request: {other:?}"),
    }
}

pub(super) fn bind(
    agent: &Agent,
    conn: &mut Conn,
    host: &ssh_key::PrivateKey,
    session: &[u8],
    forwarded: bool,
) -> Vec<u8> {
    let mut msg = vec![27u8];
    put_string(&mut msg, SESSION_BIND.as_bytes());
    msg.extend(bind_body(host, session, forwarded));
    agent.handle(conn, &msg)
}

pub(super) fn this_program() -> Conn {
    let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    Conn::new(std::process::id() as i32, 0, exe, "scrigno-test".into())
}

#[test]
fn sha1_rsa_is_refused_unless_the_person_allowed_it() {
    let (agent, blob) = agent_with(KeyGenType::Rsa, false);
    let mut conn = Conn::anonymous("t");
    // flags 0 asks for the legacy ssh-rsa signature (SHA-1): refused without asking anyone
    let nobody = declines(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, b"dati", 0)),
        vec![SSH_AGENT_FAILURE]
    );
    assert!(nobody.asked().is_none());
    let line = agent.with(|s| s.activity[0].clone());
    assert_eq!(line.outcome, crate::vault::outcome::REFUSED);
    assert!(line.detail.contains("SHA-1"));

    // rsa-sha2-256 is a normal request: the person is asked, and it is signed
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, b"dati", 2))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(person.asked().is_some());

    // after allowing it in the settings, the legacy request reaches the person too
    agent.set_policy(AuthModel::default(), true);
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, b"dati", 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(person.asked().is_some());
}

#[test]
fn later_session_bindings_never_make_a_forwarded_connection_look_local() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let mut conn = this_program();
    let (host, _) = new_key();
    assert_eq!(
        bind(&agent, &mut conn, &host, &[1u8; 32], true),
        vec![SSH_AGENT_SUCCESS]
    );
    // whoever is at the far end of the forwarding fills the connection with bindings of its own
    let mut accepted = 0;
    for n in 0..40u8 {
        if bind(&agent, &mut conn, &host, &[n.wrapping_add(2); 32], false) == vec![SSH_AGENT_SUCCESS] {
            accepted += 1;
        }
    }
    assert!(accepted < 40, "a full connection refuses more bindings");
    // the connection is still known to be forwarded: asked, with no standing approval possible
    let person = Person::answers(&agent, true, ApprovalDuration::Hours24, true);
    let login = userauth(&[2u8; 32], "git", b"publickey", &blob, None);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &login, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    let asked = person.asked().expect("a forwarded connection is asked every time");
    assert!(sign_request(&asked).forwarded && sign_request(&asked).always_ask);
}

#[test]
fn a_login_is_described_with_user_and_server_and_a_forwarded_connection_is_always_asked() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let (host, host_blob) = new_key();
    let mut conn = this_program();
    let session = [5u8; 32];
    assert_eq!(bind(&agent, &mut conn, &host, &session, true), vec![SSH_AGENT_SUCCESS]);
    let hostbound = b"publickey-hostbound-v00@openssh.com";
    let login = userauth(&session, "root", hostbound, &blob, Some(&host_blob));

    // twice: a forwarded connection never gets a standing approval, even when the person offered one
    for _ in 0..2 {
        let person = Person::answers(&agent, true, ApprovalDuration::Hours24, true);
        assert_eq!(
            agent.handle(&mut conn, &sign_msg(&blob, &login, 0))[0],
            SSH_AGENT_SIGN_RESPONSE
        );
        let asked = person.asked().expect("a forwarded connection is asked every time");
        let req = sign_request(&asked);
        assert!(req.forwarded && req.always_ask);
        assert_eq!(
            req.what,
            SignKind::Login {
                user: "root".into(),
                host_key: Some(host_blob.clone())
            }
        );
        assert_eq!(
            req.host.as_ref().unwrap().fingerprint,
            fingerprint_of(&host_blob).unwrap()
        );
        assert!(req.summary().contains("root"), "{}", req.summary());
    }
    assert_eq!(agent.with(|s| s.approvals.len()), 0, "nothing was remembered");
    let line = agent.with(|s| s.activity[0].clone());
    assert!(
        line.detail.contains("root") && line.detail.contains("SHA256:"),
        "{}",
        line.detail
    );
}

#[test]
fn git_signatures_are_named_in_the_request() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let mut conn = this_program();
    let mut data = b"SSHSIG".to_vec();
    put_string(&mut data, b"git");
    put_string(&mut data, b"");
    put_string(&mut data, b"sha512");
    put_string(&mut data, &[1u8; 64]);
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &data, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    let asked = person.asked().unwrap();
    assert_eq!(
        sign_request(&asked).what,
        SignKind::Sshsig {
            namespace: "git".into()
        }
    );
    assert_eq!(sign_request(&asked).summary(), "Git signature (commit or tag)");
}

#[test]
fn data_that_is_neither_a_login_nor_a_signature_is_flagged() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let mut conn = this_program();
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, b"arbitrary bytes", 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert_eq!(sign_request(&person.asked().unwrap()).what, SignKind::Other);
}

#[test]
fn only_a_genuine_session_binding_is_accepted() {
    let (agent, _) = agent_with(KeyGenType::Ed25519, false);
    let (host, _) = new_key();
    let (imposter, _) = new_key();
    let mut conn = Conn::anonymous("t");
    assert_eq!(bind(&agent, &mut conn, &host, &[1; 32], false), vec![SSH_AGENT_SUCCESS]);
    // signed by a key that is not the one it names
    let mut forged = vec![27u8];
    put_string(&mut forged, SESSION_BIND.as_bytes());
    let honest = bind_body(&host, &[2; 32], false);
    let fake = bind_body(&imposter, &[2; 32], false);
    let key_len = 4 + u32::from_be_bytes(honest[..4].try_into().unwrap()) as usize;
    let fake_key_len = 4 + u32::from_be_bytes(fake[..4].try_into().unwrap()) as usize;
    forged.extend_from_slice(&honest[..key_len]);
    forged.extend_from_slice(&fake[fake_key_len..]);
    assert_eq!(agent.handle(&mut conn, &forged), vec![SSH_AGENT_FAILURE]);
    // an extension nobody knows
    let mut unknown = vec![27u8];
    put_string(&mut unknown, b"unheard-of@example.com");
    assert_eq!(agent.handle(&mut conn, &unknown), vec![SSH_AGENT_FAILURE]);
}

#[test]
fn a_login_that_names_a_different_server_than_the_connection_is_refused() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let (bound_host, _) = new_key();
    let (_, other_host_blob) = new_key();
    let mut conn = this_program();
    let session = [7u8; 32];
    bind(&agent, &mut conn, &bound_host, &session, false);
    let login = userauth(
        &session,
        "anna",
        b"publickey-hostbound-v00@openssh.com",
        &blob,
        Some(&other_host_blob),
    );
    let nobody = declines(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &login, 0)),
        vec![SSH_AGENT_FAILURE]
    );
    assert!(nobody.asked().is_none());
    assert!(agent.with(|s| s.activity[0].detail.contains("does not match")));
}

#[test]
fn the_same_key_in_two_items_is_offered_once_and_asks_if_either_says_so() {
    let mut d = vault_with_key(KeyGenType::Ed25519, false);
    let mut copy = d.items[0].clone();
    copy.id = "copia".into();
    copy.title = "copia".into();
    copy.ssh.as_mut().unwrap().confirm_each_use = true;
    d.items.push(copy);
    let keys = select_keys(&d, &default_config(&d));
    assert_eq!(keys.len(), 1);
    assert!(keys[0].confirm_each_use);
}

#[test]
fn a_prompt_cut_short_by_locking_is_not_taken_for_a_refusal() {
    let d = vault_with_key(KeyGenType::Ed25519, false);
    let agent = Agent::default();
    agent.set_unlocked(true, select_keys(&d, &default_config(&d)));
    let blob = agent.with(|s| s.keys[0].blob.clone());
    let (a, b) = (agent.clone(), blob.clone());
    let waiting = std::thread::spawn(move || a.handle(&mut this_program(), &sign_msg(&b, &sshsig("git"), 0)));
    while agent.with(|s| s.pending.is_empty()) {
        std::thread::sleep(Duration::from_millis(5));
    }
    // Scrigno locks while the prompt is up: the request fails, but nobody said no
    agent.set_unlocked(false, vec![]);
    assert_eq!(waiting.join().unwrap(), vec![SSH_AGENT_FAILURE]);
    agent.set_unlocked(true, select_keys(&d, &default_config(&d)));
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut this_program(), &sign_msg(&blob, &sshsig("git"), 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(
        person.asked().is_some(),
        "asked again, not refused as if the person had said no"
    );
}

#[test]
fn activity_is_kept_for_the_vault_and_shown_newest_first() {
    let (agent, blob) = agent_with(KeyGenType::Rsa, false);
    // two programs, each refused (SHA-1) over and over: one line each, not one per request
    for path in ["/usr/bin/uno", "/usr/bin/due"] {
        let mut conn = Conn::new(0, 0, path.into(), path.into());
        for _ in 0..50 {
            agent.handle(&mut conn, &sign_msg(&blob, b"x", 0));
        }
    }
    assert!(agent.has_unsaved_activity());
    let fresh = agent.take_unsaved_activity();
    assert_eq!(
        fresh.len(),
        2,
        "a repeated refusal is logged once in a while, not each time"
    );
    assert!(!agent.has_unsaved_activity());

    // a failed save puts them back, in front of anything newer
    agent.restore_unsaved_activity(fresh.clone());
    assert_eq!(agent.take_unsaved_activity(), fresh);

    // the stored history comes first (oldest), the unsaved lines after, and the page shows newest first
    let stored = vec![Activity {
        time: 1,
        process: "old".into(),
        key: "k".into(),
        outcome: crate::vault::outcome::ALLOWED.into(),
        detail: String::new(),
    }];
    agent.restore_unsaved_activity(fresh.clone());
    agent.seed_activity(&stored);
    let shown = agent.with(|s| s.activity.clone());
    assert_eq!(shown.len(), 3);
    assert_eq!(shown[0], fresh[1]);
    assert_eq!(shown[2].process, "old");
}

/// A login as `user` over the session `session`, in the form OpenSSH signs.
pub(super) fn login(blob: &[u8], session: &[u8], user: &str) -> Vec<u8> {
    userauth(session, user, b"publickey", blob, None)
}

/// Counts the times the agent wakes the window.
fn wake_counter(agent: &Agent) -> Arc<std::sync::atomic::AtomicUsize> {
    let wakes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = wakes.clone();
    agent.set_repaint_hook(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    wakes
}

#[test]
fn a_request_nobody_answers_leaves_the_window_when_its_time_runs_out() {
    // the window draws nothing new on its own: without a wake-up the prompt would stay on screen after the failure
    // (here the "no answer" log line is what wakes it)
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    agent.set_prompt_timeout(Duration::from_millis(200));
    let wakes = wake_counter(&agent);
    let (a, b) = (agent.clone(), blob.clone());
    let waiting = std::thread::spawn(move || a.handle(&mut this_program(), &sign_msg(&b, &sshsig("git"), 0)));
    while agent.with(|s| s.pending.is_empty()) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let on_arrival = wakes.load(Ordering::SeqCst);
    assert_eq!(waiting.join().unwrap(), vec![SSH_AGENT_FAILURE]);
    assert!(agent.with(|s| s.pending.is_empty()));
    assert!(
        wakes.load(Ordering::SeqCst) > on_arrival,
        "the window is woken to drop it"
    );
}

#[test]
fn a_request_to_unlock_nobody_answers_leaves_the_window_when_its_time_runs_out() {
    let agent = Agent::default();
    agent.set_prompt_timeout(Duration::from_millis(200));
    let wakes = wake_counter(&agent);
    let a = agent.clone();
    let waiting = std::thread::spawn(move || a.handle(&mut this_program(), &[SSH_AGENTC_REQUEST_IDENTITIES]));
    while agent.with(|s| s.pending.is_empty()) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let on_arrival = wakes.load(Ordering::SeqCst);
    assert_eq!(waiting.join().unwrap(), vec![SSH_AGENT_IDENTITIES_ANSWER, 0, 0, 0, 0]);
    assert!(agent.with(|s| s.pending.is_empty()));
    assert!(
        wakes.load(Ordering::SeqCst) > on_arrival,
        "the window is woken to drop it"
    );
}
