//! GitHub's description of the latest release (`scrigno::fuzz_api::update_release_json`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::update_release_json(data));
