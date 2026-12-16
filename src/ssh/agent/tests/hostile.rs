//! Whatever a process on the socket sends, and whatever is in agent.toml, the agent answers or refuses without panicking.

use super::super::server::Conn;
use super::*;
use proptest::prelude::*;

const FAILURE: u8 = 5;
const IDENTITIES_ANSWER: u8 = 12;

fn agent() -> Agent {
    let a = Agent::default();
    // unlocked with no keys: requests are answered at once instead of waiting for a person
    a.set_unlocked(true, vec![]);
    a
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn random_messages_get_a_reply(msg in prop::collection::vec(any::<u8>(), 0..300)) {
        let reply = agent().handle(&mut Conn::anonymous("test"), &msg);
        prop_assert!(!reply.is_empty());
    }

    #[test]
    fn requests_with_random_bodies_get_the_right_kind_of_reply(
        kind in prop::sample::select(vec![11u8, 13u8, 0, 1, 255]),
        body in prop::collection::vec(any::<u8>(), 0..300),
    ) {
        let mut msg = vec![kind];
        msg.extend(body);
        let reply = agent().handle(&mut Conn::anonymous("test"), &msg);
        prop_assert!(reply[0] == FAILURE || reply[0] == IDENTITIES_ANSWER);
    }
}

#[test]
fn a_signing_request_for_a_key_that_is_not_there_is_refused() {
    // string(blob) string(data) u32(flags), all well-formed
    let mut msg = vec![13u8];
    for part in [b"not a key".as_slice(), b"data".as_slice()] {
        msg.extend_from_slice(&(part.len() as u32).to_be_bytes());
        msg.extend_from_slice(part);
    }
    msg.extend_from_slice(&0u32.to_be_bytes());
    assert_eq!(agent().handle(&mut Conn::anonymous("test"), &msg), vec![FAILURE]);
}

proptest! {
    /// agent.toml is edited by hand and read on every unlock.
    #[test]
    fn any_config_text_is_handled(text in any::<String>()) {
        let d = VaultData::new("a@b.c");
        let _ = validate_config(&text);
        let _ = select_keys(&d, &text);
    }
}
