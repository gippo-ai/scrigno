//! The squares of a QR code (`scrigno::fuzz_api::qr_squares`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::qr_squares(data));
