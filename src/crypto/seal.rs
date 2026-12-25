//! Authenticated encryption (AES-256-GCM) with associated data.
//!
//! Format 2 binds the visible file header (account, KDF parameters, which part is sealed) to every
//! ciphertext as associated data, so swapping or downgrading header fields makes decryption fail.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// The cipher wipes its key schedule and its authentication key when it is dropped: that is the `zeroize` feature
/// of `aes-gcm`, which turns on the same in the `aes` and `ghash` it uses. Without it this does not compile, so
/// a dependency update cannot lose the wiping unnoticed.
const _: fn() = || {
    fn wiped_when_dropped<T: zeroize::ZeroizeOnDrop>() {}
    wiped_when_dropped::<Aes256Gcm>();
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Sealed {
    pub nonce: String,
    pub data: String,
}

/// Unambiguous associated data: every part is length-prefixed, so ("ab", "c") never equals ("a", "bc").
pub fn aad(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in parts {
        out.extend_from_slice(&(p.len() as u32).to_be_bytes());
        out.extend_from_slice(p);
    }
    out
}

/// Seal with no associated data, as format 1 files were (kept to build them in tests).
#[cfg(test)]
pub fn seal(key: &[u8; 32], plain: &[u8]) -> Sealed {
    seal_aad(key, plain, &[])
}

pub fn seal_aad(key: &[u8; 32], plain: &[u8], aad: &[u8]) -> Sealed {
    let cipher = Aes256Gcm::new_from_slice(key).expect("key");
    let mut nonce = [0u8; 12];
    super::random::fill(&mut nonce);
    let ct = cipher
        .encrypt(&Nonce::from(nonce), Payload { msg: plain, aad })
        .expect("encrypt");
    Sealed {
        nonce: B64.encode(nonce),
        data: B64.encode(ct),
    }
}

/// Open with no associated data (the format 1 way).
#[cfg(test)]
pub fn open(key: &[u8; 32], sealed: &Sealed) -> Option<Zeroizing<Vec<u8>>> {
    open_aad(key, sealed, &[])
}

pub fn open_aad(key: &[u8; 32], sealed: &Sealed, aad: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    if sealed.nonce.len() != 16 {
        return None;
    }
    let nonce: [u8; 12] = B64.decode(&sealed.nonce).ok()?.try_into().ok()?;
    let ct = B64.decode(&sealed.data).ok()?;
    cipher
        .decrypt(&Nonce::from(nonce), Payload { msg: &ct, aad })
        .ok()
        .map(Zeroizing::new)
}

pub fn random_key() -> Zeroizing<[u8; 32]> {
    let mut k = Zeroizing::new([0u8; 32]);
    super::random::fill(&mut *k);
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open() {
        let k = random_key();
        let s = seal(&k, b"ciao");
        assert_eq!(open(&k, &s).unwrap().as_slice(), b"ciao");
        let k2 = random_key();
        assert!(open(&k2, &s).is_none());
    }

    #[test]
    fn associated_data_is_enforced() {
        let k = random_key();
        let a = aad(&[b"data", b"v2"]);
        let s = seal_aad(&k, b"segreto", &a);
        assert_eq!(open_aad(&k, &s, &a).unwrap().as_slice(), b"segreto");
        assert!(open_aad(&k, &s, &aad(&[b"keyset", b"v2"])).is_none(), "other purpose");
        assert!(open(&k, &s).is_none(), "no aad at all");
    }

    #[test]
    fn aad_parts_are_unambiguous() {
        assert_ne!(aad(&[b"ab", b"c"]), aad(&[b"a", b"bc"]));
    }

    #[test]
    fn tampering_is_detected() {
        let k = random_key();
        let mut s = seal(&k, b"ciao");
        let mut ct = B64.decode(&s.data).unwrap();
        ct[0] ^= 1;
        s.data = B64.encode(ct);
        assert!(open(&k, &s).is_none());
    }
}
