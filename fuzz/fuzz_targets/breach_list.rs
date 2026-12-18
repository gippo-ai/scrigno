//! A leaked-password list opened and searched (`scrigno::fuzz_api::breach_list`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::breach_list(data));
