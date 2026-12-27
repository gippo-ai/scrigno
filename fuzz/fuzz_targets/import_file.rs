//! A file exported by another password manager, read and added to a vault (`scrigno::fuzz_api::import_file`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::import_file(data));
