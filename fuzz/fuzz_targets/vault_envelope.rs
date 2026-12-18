//! The vault file's header and envelope (`scrigno::fuzz_api::vault_envelope`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::vault_envelope(data));
