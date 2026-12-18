//! A `SHA256SUMS` list and its signature (`scrigno::fuzz_api::update_signature`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::update_signature(data));
