//! A picture file with a QR code in it (`scrigno::fuzz_api::qr_picture`).
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| scrigno::fuzz_api::qr_picture(data));
