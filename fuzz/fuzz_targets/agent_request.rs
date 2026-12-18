//! What a client sends inside a signing or session-binding request (`scrigno::fuzz_api::agent_request`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::agent_request(data));
