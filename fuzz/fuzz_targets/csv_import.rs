//! A CSV file imported as logins, exported and imported again (`scrigno::fuzz_api::csv_import`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::csv_import(data));
