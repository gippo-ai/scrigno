//! Keys limited to some servers: what they sign, what they are offered to, and that nobody is asked about the rest.

use super::super::protocol::{SSH_AGENT_FAILURE, SSH_AGENT_SIGN_RESPONSE, SSH_AGENTC_REQUEST_IDENTITIES};
use super::super::request::fingerprint_of;
use super::super::request::tests::{key as new_key, userauth};
use super::super::server::Conn;
use super::behaviour::{approves, bind, declines, login, sign_msg, sshsig, this_program};
use super::*;
use crate::vault::{KeyGenType, SshServer};

const HOSTBOUND: &[u8] = b"publickey-hostbound-v00@openssh.com";

fn server(host_blob: &[u8]) -> SshServer {
    SshServer {
        name: "git.example".into(),
        fingerprint: fingerprint_of(host_blob).unwrap(),
    }
}

fn key_for(servers: &[SshServer]) -> Item {
    let mut i = Item::new(Category::SshKey, "");
    let mut ssh = crate::ssh::keys::generate(KeyGenType::Ed25519, 0, "k").unwrap();
    ssh.servers = servers.to_vec();
    i.ssh = Some(ssh);
    i
}

fn agent_of(items: Vec<Item>) -> (Agent, Vec<Vec<u8>>) {
    let mut d = VaultData::new("t");
    let v = d.vaults[0].id.clone();
    d.items = items;
    d.items.iter_mut().for_each(|i| i.vault.clone_from(&v));
    let keys = select_keys(&d, &default_config(&d));
    let blobs = keys.iter().map(|k| k.blob.clone()).collect();
    let agent = Agent::default();
    agent.set_unlocked(true, keys);
    (agent, blobs)
}

fn signed(reply: &[u8]) -> bool {
    reply[0] == SSH_AGENT_SIGN_RESPONSE
}

#[test]
fn a_limited_key_signs_in_on_its_server_and_nowhere_else() {
    let (host, host_blob) = new_key();
    let (other, other_blob) = new_key();
    let (agent, blobs) = agent_of(vec![key_for(&[server(&host_blob)])]);
    let blob = &blobs[0];

    // tied to the server by the session, or by being named in what is signed
    let mut conn = this_program();
    bind(&agent, &mut conn, &host, &[1; 32], false);
    let person = approves(&agent);
    assert!(signed(
        &agent.handle(&mut conn, &sign_msg(blob, &login(blob, &[1; 32], "anna"), 0))
    ));
    assert!(person.asked().is_some(), "the limit does not stand for a yes");
    let named = userauth(&[2; 32], "anna", HOSTBOUND, blob, Some(&host_blob));
    let _person = approves(&agent);
    assert!(signed(&agent.handle(&mut this_program(), &sign_msg(blob, &named, 0))));

    // the other server, by session and by name; a login tied to none; a session that is not the one of the login; other
    // signatures, also on a connection to the right server
    let mut elsewhere = this_program();
    bind(&agent, &mut elsewhere, &other, &[3; 32], false);
    let elsewhere_named = userauth(&[2; 32], "anna", HOSTBOUND, blob, Some(&other_blob));
    let refused = |conn: &mut Conn, data: Vec<u8>| {
        let nobody = declines(&agent);
        assert_eq!(agent.handle(conn, &sign_msg(blob, &data, 0)), [SSH_AGENT_FAILURE]);
        assert!(nobody.asked().is_none(), "refused without asking");
    };
    refused(&mut elsewhere, login(blob, &[3; 32], "anna"));
    refused(&mut this_program(), elsewhere_named);
    refused(&mut this_program(), login(blob, &[1; 32], "anna"));
    refused(&mut conn, login(blob, &[9; 32], "anna"));
    refused(&mut conn, sshsig("git"));
    refused(&mut conn, b"anything".to_vec());
    assert!(agent.with(|s| s.activity[0].detail.contains("limited to other servers")));
}

#[test]
fn a_key_is_not_offered_to_a_server_it_is_not_for() {
    let (host, host_blob) = new_key();
    let (other, _) = new_key();
    let (agent, _) = agent_of(vec![key_for(&[server(&host_blob)]), key_for(&[])]);
    let offered = |conn: &mut Conn| {
        let reply = agent.handle(conn, &[SSH_AGENTC_REQUEST_IDENTITIES]);
        u32::from_be_bytes(reply[1..5].try_into().unwrap())
    };
    assert_eq!(offered(&mut this_program()), 2, "ssh-add -l names no server");
    let mut conn = this_program();
    bind(&agent, &mut conn, &host, &[1; 32], true);
    assert_eq!(offered(&mut conn), 2);
    // from there on to another server, through the forwarded agent
    bind(&agent, &mut conn, &other, &[2; 32], false);
    assert_eq!(offered(&mut conn), 1);
}

#[test]
fn the_same_key_in_two_items_has_the_limits_of_both() {
    let (host, host_blob) = new_key();
    let (other, other_blob) = new_key();
    let twins = |a: &[SshServer], b: &[SshServer]| {
        let first = key_for(a);
        let mut second = first.clone();
        second.id = "twin".into();
        second.ssh.as_mut().unwrap().servers = b.to_vec();
        agent_of(vec![first, second])
    };
    let signs_on = |(agent, blobs): &(Agent, Vec<Vec<u8>>), host| {
        let mut conn = this_program();
        bind(agent, &mut conn, host, &[1; 32], false);
        let _person = approves(agent);
        signed(&agent.handle(&mut conn, &sign_msg(&blobs[0], &login(&blobs[0], &[1; 32], "a"), 0)))
    };
    let limited = twins(&[], &[server(&host_blob)]);
    assert_eq!((signs_on(&limited, &host), signs_on(&limited, &other)), (true, false));
    let apart = twins(&[server(&other_blob)], &[server(&host_blob)]);
    assert_eq!((signs_on(&apart, &host), signs_on(&apart, &other)), (false, false));
}

#[test]
fn a_permitted_server_cannot_pass_another_ones_session_for_its_own() {
    let (host, host_blob) = new_key();
    let (_, other_blob) = new_key();
    let (agent, blobs) = agent_of(vec![key_for(&[server(&host_blob)])]);
    let blob = &blobs[0];
    // the agent is forwarded to the server, which opens a session with another one and signs its identifier itself
    let mut conn = this_program();
    bind(&agent, &mut conn, &host, &[1; 32], true);
    bind(&agent, &mut conn, &host, &[2; 32], false);
    let nobody = declines(&agent);
    let reply = agent.handle(&mut conn, &sign_msg(blob, &login(blob, &[2; 32], "anna"), 0));
    assert_eq!(reply, [SSH_AGENT_FAILURE]);
    let named = userauth(&[2; 32], "anna", HOSTBOUND, blob, Some(&other_blob));
    assert_eq!(agent.handle(&mut conn, &sign_msg(blob, &named, 0)), [SSH_AGENT_FAILURE]);
    assert!(nobody.asked().is_none());
    // a login that names the server is of no use on another, so it goes on to be asked about
    let named = userauth(&[2; 32], "anna", HOSTBOUND, blob, Some(&host_blob));
    let _person = approves(&agent);
    assert!(signed(&agent.handle(&mut conn, &sign_msg(blob, &named, 0))));
}

#[test]
fn a_forwarded_login_that_names_no_server_is_shown_as_such() {
    let (host, _) = new_key();
    let (agent, blobs) = agent_of(vec![key_for(&[])]);
    let mut conn = this_program();
    bind(&agent, &mut conn, &host, &[1; 32], true);
    bind(&agent, &mut conn, &host, &[2; 32], false);
    let person = approves(&agent);
    assert!(signed(&agent.handle(
        &mut conn,
        &sign_msg(&blobs[0], &login(&blobs[0], &[2; 32], "anna"), 0)
    )));
    assert_eq!(super::behaviour::sign_request(&person.asked().unwrap()).host, None);
}
