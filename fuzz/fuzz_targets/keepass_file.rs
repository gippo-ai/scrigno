//! A KeePass database, or what is inside one (`scrigno::fuzz_api::keepass_file`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::keepass_file(data));
