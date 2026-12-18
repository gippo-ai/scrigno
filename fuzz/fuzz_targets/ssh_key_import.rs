//! A private key pasted into the importer (`scrigno::fuzz_api::ssh_key_import`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::ssh_key_import(data));
