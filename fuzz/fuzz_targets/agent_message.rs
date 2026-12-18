//! A raw message on the SSH agent socket (`scrigno::fuzz_api::agent_message`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::agent_message(data));
