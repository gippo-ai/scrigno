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
