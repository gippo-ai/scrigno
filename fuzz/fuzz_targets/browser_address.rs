//! A `scrigno://` reference (`scrigno::fuzz_api::browser_address`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::browser_address(data));
