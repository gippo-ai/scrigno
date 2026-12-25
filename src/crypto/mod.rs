//! Cryptography for the local vault: the Secret Key, key derivation and authenticated encryption.
//!
//! `secret_key` makes and parses the Secret Key, `kdf` derives the unlock key from it and the master
//! password (Argon2id, plus the legacy PBKDF2 of format 1 files), `seal` encrypts with AES-256-GCM and
//! associated data, `random` is where every random value comes from (the system's generator). Keys are
//! returned in `Zeroizing` wrappers so they are wiped when dropped.
//! Format 1 follows the two-secret key derivation described in 1Password's public security white paper
//! (PBKDF2 for the password, HKDF for the Secret Key); it is only read, to upgrade old files.

mod kdf;
pub mod random;
mod seal;
mod secret_key;

pub use kdf::{KdfParams, derive_unlock_key};
#[cfg(test)]
pub use seal::seal;
pub use seal::{Sealed, aad, open_aad, random_key, seal_aad};
pub use secret_key::{SECRET_KEY_ALPHABET, format_secret_key, new_account_id, new_secret_key, normalize_secret_key};
