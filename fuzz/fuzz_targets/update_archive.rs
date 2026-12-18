//! A downloaded release archive (`scrigno::fuzz_api::update_archive`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::update_archive(data));
