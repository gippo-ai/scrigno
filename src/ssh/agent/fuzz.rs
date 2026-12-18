//! Entry points for the fuzzers (see `crate::fuzz_api`) into what is private to the agent: the handling of a raw
//! message, and the parsers of what a client sends inside a signing or session-binding request. Fuzzing builds on
//! Unix only; never part of a normal build.

use super::Agent;
use super::protocol::Reader;
use super::request::{classify, fingerprint_of, parse_session_bind};
use super::server::Conn;

/// One raw agent message on an unlocked agent that holds no keys: it must always get a reply.
pub fn message(data: &[u8]) {
    let agent = Agent::default();
    agent.set_unlocked(true, vec![]);
    let reply = agent.handle(&mut Conn::anonymous("fuzz"), data);
    assert!(!reply.is_empty(), "the agent answered with nothing");
}

/// What a client puts inside requests: the data to sign (with the key it names), a session binding and a host key.
/// The first byte says where the key blob ends and the data begins.
pub fn request(data: &[u8]) {
    let (cut, rest) = data.split_first().map_or((0, &[][..]), |(c, r)| (usize::from(*c), r));
    let (key, body) = rest.split_at(cut.min(rest.len()));
    let _ = classify(body, key);
    let _ = parse_session_bind(&mut Reader::new(body));
    let _ = fingerprint_of(body);
}
