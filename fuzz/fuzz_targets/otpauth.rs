//! An `otpauth://` address or a bare one-time-code secret (`scrigno::fuzz_api::otpauth`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::otpauth(data));
