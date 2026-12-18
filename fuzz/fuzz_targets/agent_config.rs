//! The text of `agent.toml` (`scrigno::fuzz_api::agent_config`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::agent_config(data));
