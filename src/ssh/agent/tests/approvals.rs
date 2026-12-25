//! Standing approvals: what they cover, what they never cover, when they end, and how a flood of requests is held back.

use super::super::protocol::{SSH_AGENT_FAILURE, SSH_AGENT_SIGN_RESPONSE, SSH_AGENT_SUCCESS, put_string};
use super::super::request::SESSION_BIND;
use super::super::request::tests::{bind_body, key as new_key};
use super::super::server::Conn;
use super::behaviour::{
    Person, agent_with, approves, bind, declines, login, sign_msg, sign_request, sshsig, this_program,
};
use super::*;
use crate::vault::KeyGenType;

#[test]
fn a_standing_approval_covers_the_same_program_and_nothing_else() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let git = sshsig("git");
    let data = git.as_slice();
    let mut conn = this_program();

    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, data, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(person.asked().is_some(), "the first time the person is asked");

    let nobody = declines(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, data, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(nobody.asked().is_none(), "the same program is not asked again");

    // a different program, even if it gets to the agent from a path that was approved before, is asked
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/agent-approvals");
    std::fs::create_dir_all(&dir).unwrap();
    let other = dir.join("other-program");
    std::fs::write(&other, b"a different program").unwrap();
    let mut stranger = Conn::new(0, 0, other.to_string_lossy().into_owned(), "other".into());
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut stranger, &sign_msg(&blob, data, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(person.asked().is_some());

    // a program that cannot be identified is asked every time, however often it was approved
    let mut ghost = Conn::new(0, 0, "/no/such/program".into(), "ghost".into());
    for _ in 0..2 {
        let person = approves(&agent);
        assert_eq!(
            agent.handle(&mut ghost, &sign_msg(&blob, data, 0))[0],
            SSH_AGENT_SIGN_RESPONSE
        );
        let asked = person.asked().expect("an unidentified program is always asked");
        assert_eq!(asked.exe_sha256, None);
    }
}

#[test]
fn replacing_the_program_at_an_approved_path_voids_the_approval() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let git = sshsig("git");
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/agent-approvals");
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("tool");
    let path = program.to_string_lossy().into_owned();
    std::fs::write(&program, b"the program the person approved").unwrap();
    let mut conn = Conn::new(0, 0, path.clone(), "tool".into());
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &git, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(person.asked().is_some());

    // control: the same, unchanged program is remembered (so what follows is really about the replacement)
    let mut same = Conn::new(0, 0, path.clone(), "tool".into());
    let nobody = declines(&agent);
    assert_eq!(
        agent.handle(&mut same, &sign_msg(&blob, &git, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(nobody.asked().is_none(), "the approved program is not asked again");

    // something else is put at the same path (a new connection, so it is looked at again)
    std::fs::write(&program, b"malware wearing its name, and longer").unwrap();
    let mut swapped = Conn::new(0, 0, path, "tool".into());
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut swapped, &sign_msg(&blob, &git, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(person.asked().is_some(), "the approval was for the old content");
}

#[test]
fn a_key_set_to_confirm_each_use_is_never_remembered() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, true);
    let mut conn = this_program();
    for _ in 0..2 {
        let person = Person::answers(&agent, true, ApprovalDuration::Hours24, true);
        assert_eq!(
            agent.handle(&mut conn, &sign_msg(&blob, b"x", 0))[0],
            SSH_AGENT_SIGN_RESPONSE
        );
        let asked = person.asked().expect("asked every time");
        assert!(sign_request(&asked).always_ask);
    }
    assert_eq!(agent.with(|s| s.approvals.len()), 0);
}

#[test]
fn a_standing_approval_is_for_the_login_that_was_shown_and_not_for_another() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let (host_a, _) = new_key();
    let (host_b, _) = new_key();
    let mut conn = this_program();
    bind(&agent, &mut conn, &host_a, &[1; 32], false);
    bind(&agent, &mut conn, &host_b, &[2; 32], false);

    // the person approves "git on server A", remembered
    let person = Person::answers(&agent, true, ApprovalDuration::UntilLock, false);
    let reply = agent.handle(&mut conn, &sign_msg(&blob, &login(&blob, &[1; 32], "git"), 0));
    assert_eq!(reply[0], SSH_AGENT_SIGN_RESPONSE);
    assert!(person.asked().is_some());

    // the same login again: not asked
    let nobody = declines(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &login(&blob, &[1; 32], "git"), 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(nobody.asked().is_none());

    // but another user on the same server, the same user on another server, and a Git signature are each asked
    for (what, data) in [
        ("another user", login(&blob, &[1; 32], "root")),
        ("another server", login(&blob, &[2; 32], "git")),
        ("a Git signature", sshsig("git")),
    ] {
        let person = approves(&agent);
        assert_eq!(
            agent.handle(&mut conn, &sign_msg(&blob, &data, 0))[0],
            SSH_AGENT_SIGN_RESPONSE,
            "{what}"
        );
        assert!(
            person.asked().is_some(),
            "{what} must be asked: the approval was for something else"
        );
    }
}

#[test]
fn what_cannot_be_scoped_is_asked_every_time_even_after_being_approved() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let mut conn = this_program();
    // unrecognised data, and a login with no verified server behind it (an older client, or a hostile one)
    let unrecognised = b"arbitrary bytes".to_vec();
    let unbound_login = login(&blob, &[9; 32], "git");
    for (what, data) in [
        ("unrecognised data", unrecognised),
        ("a login with no session binding", unbound_login),
    ] {
        for _ in 0..2 {
            let person = Person::answers(&agent, true, ApprovalDuration::Hours24, true);
            assert_eq!(
                agent.handle(&mut conn, &sign_msg(&blob, &data, 0))[0],
                SSH_AGENT_SIGN_RESPONSE,
                "{what}"
            );
            let asked = person
                .asked()
                .unwrap_or_else(|| panic!("{what} must be asked every time"));
            assert!(
                sign_request(&asked).always_ask && !sign_request(&asked).ask_reason.is_empty(),
                "{what}"
            );
        }
    }
    assert_eq!(agent.with(|s| s.approvals.len()), 0, "nothing was remembered");
}

/// Sign a Git commit with an approval that lasts, so that any later request for the same is answered without asking.
fn approve_git_until_lock(agent: &Agent, blob: &[u8]) {
    let person = approves(agent);
    let reply = agent.handle(&mut this_program(), &sign_msg(blob, &sshsig("git"), 0));
    assert_eq!(reply[0], SSH_AGENT_SIGN_RESPONSE);
    assert!(person.asked().is_some());
    assert_eq!(agent.approval_count(), 1);
}

#[test]
fn a_binding_that_cannot_be_verified_keeps_standing_approvals_off_the_connection() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    approve_git_until_lock(&agent, &blob);

    // the client says the connection is forwarded, in a binding whose signature the agent cannot check
    let (host, _) = new_key();
    let mut msg = vec![27u8];
    put_string(&mut msg, SESSION_BIND.as_bytes());
    let mut body = bind_body(&host, &[1; 32], true);
    let last_of_signature = body.len() - 2;
    body[last_of_signature] ^= 1;
    msg.extend(body);
    let mut conn = this_program();
    assert_eq!(agent.handle(&mut conn, &msg), vec![SSH_AGENT_FAILURE]);
    // a good binding afterwards does not make up for it
    assert_eq!(bind(&agent, &mut conn, &host, &[2; 32], false), vec![SSH_AGENT_SUCCESS]);

    let person = declines(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &sshsig("git"), 0)),
        vec![SSH_AGENT_FAILURE]
    );
    let asked = person.asked().expect("the person is asked");
    assert!(sign_request(&asked).always_ask && !sign_request(&asked).ask_reason.is_empty());
}

#[test]
fn a_binding_refused_because_the_connection_is_full_keeps_standing_approvals_off_it() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    approve_git_until_lock(&agent, &blob);

    let (host, _) = new_key();
    let mut conn = this_program();
    let mut session = 0u8;
    while bind(&agent, &mut conn, &host, &[session; 32], false) == vec![SSH_AGENT_SUCCESS] {
        session += 1;
    }

    let person = declines(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &sshsig("git"), 0)),
        vec![SSH_AGENT_FAILURE]
    );
    assert!(
        person.asked().is_some(),
        "what the refused binding said about forwarding is not known"
    );
}

#[test]
fn revoking_forgets_every_approval_and_a_timed_one_runs_out_even_asleep() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let git = sshsig("git");
    let mut conn = this_program();
    let person = Person::answers(&agent, true, ApprovalDuration::Hours4, false);
    agent.handle(&mut conn, &sign_msg(&blob, &git, 0));
    person.asked().unwrap();
    assert_eq!(agent.approval_count(), 1);

    // five hours pass on the wall clock (the machine slept: a monotonic clock would not have noticed)
    agent.with(|s| s.approvals[0].since = crate::idle::Activity::ago(Duration::from_secs(5 * 3600)));
    assert_eq!(
        agent.approval_count(),
        0,
        "a four-hour approval does not outlive five hours"
    );

    let person = Person::answers(&agent, true, ApprovalDuration::UntilLock, false);
    agent.handle(&mut conn, &sign_msg(&blob, &git, 0));
    person.asked().unwrap();
    assert_eq!(agent.approval_count(), 1);
    agent.revoke_all();
    assert_eq!(agent.approval_count(), 0);
    let person = approves(&agent);
    agent.handle(&mut conn, &sign_msg(&blob, &git, 0));
    assert!(person.asked().is_some(), "asked again after a revoke");
}

#[test]
fn a_refused_program_is_not_asked_about_again_for_a_while_and_others_are() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let git = sshsig("git");
    let mut conn = this_program();
    let person = Person::answers(&agent, false, ApprovalDuration::UntilLock, false);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &git, 0)),
        vec![SSH_AGENT_FAILURE]
    );
    assert!(person.asked().is_some());

    // straight away again: refused without bothering the person
    let nobody = approves(&agent);
    assert_eq!(
        agent.handle(&mut conn, &sign_msg(&blob, &git, 0)),
        vec![SSH_AGENT_FAILURE]
    );
    assert!(
        nobody.asked().is_none(),
        "no prompt for a program that was just refused"
    );
    assert!(agent.with(|s| s.activity[0].detail.contains("recently refused")));

    // another program is asked as usual
    let mut other = Conn::new(0, 0, "/no/such/other-program".into(), "other".into());
    let person = approves(&agent);
    assert_eq!(
        agent.handle(&mut other, &sign_msg(&blob, &git, 0))[0],
        SSH_AGENT_SIGN_RESPONSE
    );
    assert!(person.asked().is_some());
}

#[test]
fn requests_beyond_the_waiting_limit_are_refused_at_once() {
    let (agent, blob) = agent_with(KeyGenType::Ed25519, false);
    let git = sshsig("git");
    let msg = sign_msg(&blob, &git, 0);
    // MAX_PENDING different programs each leave a request waiting for the person
    let waiting: Vec<_> = (0..super::super::MAX_PENDING)
        .map(|i| {
            let (a, m) = (agent.clone(), msg.clone());
            std::thread::spawn(move || {
                let mut conn = Conn::new(0, 0, format!("/no/such/program-{i}"), format!("p{i}"));
                a.handle(&mut conn, &m)
            })
        })
        .collect();
    while agent.with(|s| s.pending.len()) < super::super::MAX_PENDING {
        std::thread::sleep(Duration::from_millis(5));
    }
    // one more is turned away without a prompt
    let mut late = Conn::new(0, 0, "/no/such/one-too-many".into(), "late".into());
    assert_eq!(agent.handle(&mut late, &msg), vec![SSH_AGENT_FAILURE]);
    assert_eq!(
        agent.with(|s| s.pending.len()),
        super::super::MAX_PENDING,
        "the queue did not grow"
    );
    // let the waiting ones go
    for p in agent.with(|s| s.pending.clone()) {
        agent.decide(p.id, false, ApprovalDuration::UntilLock, false);
    }
    for t in waiting {
        assert_eq!(t.join().unwrap(), vec![SSH_AGENT_FAILURE]);
    }
}
