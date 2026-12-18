//! A `scrigno://` reference (`scrigno::fuzz_api::cli_reference`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::cli_reference(data));
