//! Release notes shown in the update window (`scrigno::fuzz_api::update_notes`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::update_notes(data));
