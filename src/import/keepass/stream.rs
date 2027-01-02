//! The second encryption of the values marked as protected. All of them are one text for it, in the order they have in the file.

use super::{damaged, unsupported};
use chacha20::ChaCha20;
use chacha20::cipher::{KeyIvInit, StreamCipher};
use salsa20::Salsa20;
use sha2::{Digest, Sha256, Sha512};
use zeroize::Zeroizing;

/// How the values are encrypted, and with what.
#[derive(Clone)]
pub(super) struct Protection {
    kind: u32,
    key: Zeroizing<Vec<u8>>,
}

pub(super) enum Stream {
    None,
    Salsa20(Box<Salsa20>),
    ChaCha20(Box<ChaCha20>),
}

/// The same in every database: it is the key that changes.
const SALSA20_NONCE: [u8; 8] = [0xE8, 0x30, 0x09, 0x4B, 0x97, 0x20, 0x5D, 0x2A];

impl Protection {
    pub const NONE: u32 = 0;

    /// An error for a kind that is not known.
    pub fn new(kind: u32, key: &[u8]) -> Result<Protection, String> {
        let key = Zeroizing::new(key.to_vec());
        let protection = Protection { kind, key };
        protection.start().map(|_| protection)
    }

    /// At the first value.
    pub fn start(&self) -> Result<Stream, String> {
        let key = &*self.key;
        match self.kind {
            Self::NONE => Ok(Stream::None),
            2 => {
                let key = Sha256::digest(key);
                let cipher = Salsa20::new_from_slices(&key, &SALSA20_NONCE).map_err(|_| damaged())?;
                Ok(Stream::Salsa20(Box::new(cipher)))
            }
            3 => {
                let hash = Sha512::digest(key);
                let (key, rest) = hash.split_at(32);
                let cipher = ChaCha20::new_from_slices(key, &rest[..12]).map_err(|_| damaged())?;
                Ok(Stream::ChaCha20(Box::new(cipher)))
            }
            _ => Err(unsupported(t!(
                "the way it protects passwords is not known",
                "il modo in cui protegge le password non è conosciuto"
            ))),
        }
    }
}

impl Stream {
    /// Take the encryption off the next value, or put it on.
    pub fn apply(&mut self, value: &mut [u8]) -> Result<(), String> {
        match self {
            Stream::None => Ok(()),
            Stream::Salsa20(s) => s.try_apply_keystream(value).map_err(|_| damaged()),
            Stream::ChaCha20(s) => s.try_apply_keystream(value).map_err(|_| damaged()),
        }
    }
}
