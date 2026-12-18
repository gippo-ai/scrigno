//! One framed request on the command-line socket (`scrigno::fuzz_api::cli_message`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::cli_message(data));
