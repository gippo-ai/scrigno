//! Passkeys: which site one belongs to, and the authenticator's side of WebAuthn Level 3.
//!
//! `rp` decides whether a page may name a site, `authenticator` makes a key pair or a signature and writes the few fixed
//! structures around them. Pure code: it knows nothing of the vault, the window or the browser, and it asks nobody. That
//! the person agreed, and whether they typed their password, is for the caller to know and to say truthfully.
//!
//! One algorithm (ES256, the one every site accepts), no attestation, no counter, and an all-zero model identifier, so
//! nothing here tells a site which program it is talking to.

pub mod authenticator;
pub mod rp;
#[cfg(test)]
mod tests;

/// The COSE number of ES256: ECDSA on P-256 with SHA-256.
pub const ES256: i64 = -7;

/// Bytes the way WebAuthn writes them in JSON: base64url without padding.
pub fn encode(bytes: &[u8]) -> String {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    URL_SAFE_NO_PAD.decode(text).ok()
}

/// The specification's own limits, in bytes.
pub const MAX_HANDLE: usize = 64;
pub const MAX_ID: usize = 1023;
/// How much of a name is kept, in characters.
pub const MAX_NAME: usize = 120;

/// `text` as it is written when read and written again, if it stands for 1 to `max` bytes.
pub fn bytes(text: &str, max: usize) -> Option<String> {
    decode(text)
        .filter(|b| (1..=max).contains(&b.len()))
        .map(|b| encode(&b))
}
