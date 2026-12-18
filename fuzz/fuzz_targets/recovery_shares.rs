//! Text pasted into the recovery box (`scrigno::fuzz_api::recovery_shares`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::recovery_shares(data));
