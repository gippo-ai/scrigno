//! A `scrigno://` reference (`scrigno::fuzz_api::browser_message`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::browser_message(data));
