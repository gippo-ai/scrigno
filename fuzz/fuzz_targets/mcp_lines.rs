//! Lines an AI agent sends to `scrigno mcp` (`scrigno::fuzz_api::mcp_lines`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::mcp_lines(data));
