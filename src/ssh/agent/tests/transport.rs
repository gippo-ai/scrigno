//! The agent over a real endpoint (a Unix socket, a named pipe on Windows): the wire framing, a stop that really stops, and
//! a restart straight after it.

use super::*;
use crate::ipc;
use std::io::{Read, Write};

/// One framed message: 4 bytes of length, then the body.
fn exchange(stream: &mut ipc::Stream, body: &[u8]) -> Vec<u8> {
    let mut msg = (body.len() as u32).to_be_bytes().to_vec();
    msg.extend_from_slice(body);
    stream.write_all(&msg).unwrap();
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).unwrap();
    let mut reply = vec![0u8; u32::from_be_bytes(len) as usize];
    stream.read_exact(&mut reply).unwrap();
    reply
}

fn scratch(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("scrigno-agent-{name}-{}", std::process::id()))
}

fn one_key() -> Vec<AgentKey> {
    let mut d = VaultData::new("t");
    let v = d.vaults[0].id.clone();
    let mut i = Item::new(Category::SshKey, &v);
    i.title = "prova".into();
    i.ssh = Some(crate::ssh::keys::generate(crate::vault::KeyGenType::Ed25519, 0, "prova").unwrap());
    d.items.push(i);
    select_keys(&d, &default_config(&d))
}

#[test]
fn a_client_lists_keys_over_the_endpoint_and_a_restart_works_at_once() {
    let dir = scratch("transport");
    let path = ipc::endpoint(&dir, "agent");
    let agent = Agent::default();
    agent.set_unlocked(true, one_key());
    for round in 0..2 {
        agent.start_at(path.clone());
        assert!(
            agent.with(|s| s.running && s.error.is_none()),
            "round {round}: {:?}",
            agent.with(|s| s.error.clone())
        );
        let mut client = ipc::connect(&path).unwrap();
        // two requests on one connection: the agent keeps serving it
        for _ in 0..2 {
            let reply = exchange(&mut client, &[protocol::SSH_AGENTC_REQUEST_IDENTITIES]);
            assert_eq!(reply[0], protocol::SSH_AGENT_IDENTITIES_ANSWER);
            assert_eq!(
                u32::from_be_bytes(reply[1..5].try_into().unwrap()),
                1,
                "one key is offered"
            );
        }
        // an unknown request type is a failure, not a hang-up
        assert_eq!(exchange(&mut client, &[0]), vec![protocol::SSH_AGENT_FAILURE]);
        drop(client);
        // stopped, and started again in the very next call
        agent.stop();
    }
    agent.start_at(path.clone());
    assert!(agent.with(|s| s.running), "{:?}", agent.with(|s| s.error.clone()));
    agent.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
