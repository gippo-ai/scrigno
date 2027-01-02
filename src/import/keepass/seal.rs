//! Taking the encryption off: what says that the key is right, what says that the file is whole, and the contents.

use super::header::{Cipher, Header};
use super::stream::Protection;
use super::{Bytes, MAX, damaged, wrong_key};
use aes::cipher::{BlockModeDecrypt, KeyIvInit, StreamCipher, block_padding::Pkcs7};
use flate2::read::GzDecoder;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256, Sha512};
use std::io::Read;
use std::ops::Range;
use zeroize::Zeroizing;

/// What is in a database, out of its encryption but for the protected values.
pub(super) struct Contents {
    bytes: Vec<u8>,
    /// Where the XML starts.
    xml: usize,
    /// Version 4: where each attached file is.
    pub files: Option<Vec<Range<usize>>>,
    pub protection: Protection,
    /// Version 3.1: the hash the XML must have of the header, which nothing else vouches for.
    pub header_hash: Option<[u8; 32]>,
}

impl Contents {
    pub fn xml(&self) -> Result<&str, String> {
        let text = self.bytes.get(self.xml..).and_then(|x| std::str::from_utf8(x).ok());
        let text = text.ok_or_else(damaged)?;
        Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
    }

    pub fn file(&self, at: usize) -> Option<&[u8]> {
        self.bytes.get(self.files.as_ref()?.get(at)?.clone())
    }

    /// Version 3.1: nothing but XML.
    pub fn with_files_inside(bytes: Vec<u8>, protection: Protection, header_hash: Option<[u8; 32]>) -> Contents {
        Contents {
            bytes,
            xml: 0,
            files: None,
            protection,
            header_hash,
        }
    }

    /// Version 4: a second header, with the attached files in it, then the XML.
    pub fn with_files_before(bytes: Vec<u8>) -> Result<Contents, String> {
        let mut rest = Bytes(&bytes);
        let (mut files, mut kind, mut key) = (vec![], None, &[][..]);
        loop {
            let [id] = rest.array().ok_or_else(damaged)?;
            let len = rest.u32().ok_or_else(damaged)? as usize;
            let value = rest.take(len).ok_or_else(damaged)?;
            match id {
                0 => break,
                1 => kind = value.try_into().ok().map(u32::from_le_bytes),
                2 => key = value,
                3 => {
                    let end = bytes.len() - rest.0.len();
                    // after a byte that only says whether it is to be protected in memory
                    files.push((end - len + len.min(1))..end);
                }
                _ => {}
            }
        }
        let protection = Protection::new(kind.ok_or_else(damaged)?, key)?;
        let xml = bytes.len() - rest.0.len();
        Ok(Contents {
            bytes,
            xml,
            files: Some(files),
            protection,
            header_hash: None,
        })
    }
}

/// `derived` is the key `cost` made. Whether it is right is known before anything is decrypted in version 4, after in 3.1.
pub(super) fn open(header: &Header, file: &[u8], derived: &[u8; 32]) -> Result<Contents, String> {
    let (plain, body) = file.split_at_checked(header.len).ok_or_else(damaged)?;
    let key = Zeroizing::new(<[u8; 32]>::from(
        Sha256::new().chain_update(header.seed).chain_update(derived).finalize(),
    ));
    let Some(old) = &header.old else {
        let sealed = sealed_blocks(header, plain, body, derived)?;
        let bytes = unpack(header, decrypt(header, &key, sealed).ok_or_else(damaged)?)?;
        return Contents::with_files_before(bytes);
    };
    let bytes = decrypt(header, &key, body.to_vec()).ok_or_else(wrong_key)?;
    let blocks = bytes.strip_prefix(&old.start).ok_or_else(wrong_key)?;
    let bytes = unpack(header, hashed_blocks(blocks).ok_or_else(damaged)?)?;
    let hash = Sha256::digest(plain).into();
    Ok(Contents::with_files_inside(bytes, old.protection.clone(), Some(hash)))
}

fn decrypt(header: &Header, key: &[u8; 32], mut bytes: Vec<u8>) -> Option<Vec<u8>> {
    match header.cipher {
        Cipher::Aes => {
            let cipher = cbc::Decryptor::<aes::Aes256>::new_from_slices(key, &header.iv).ok()?;
            let len = cipher.decrypt_padded::<Pkcs7>(&mut bytes).ok()?.len();
            bytes.truncate(len);
        }
        Cipher::ChaCha20 => {
            let mut cipher = chacha20::ChaCha20::new_from_slices(key, &header.iv).ok()?;
            cipher.try_apply_keystream(&mut bytes).ok()?;
        }
    }
    Some(bytes)
}

/// Version 4: the hash and the HMAC of the header, then blocks with the HMAC of each, the last one empty.
fn sealed_blocks(header: &Header, plain: &[u8], body: &[u8], derived: &[u8; 32]) -> Result<Vec<u8>, String> {
    let base = Sha512::new().chain_update(header.seed).chain_update(derived);
    let base = Zeroizing::new(<[u8; 64]>::from(base.chain_update([1]).finalize()));
    let mac = |number: u64| {
        let key = Sha512::new()
            .chain_update(number.to_le_bytes())
            .chain_update(*base)
            .finalize();
        <Hmac<Sha256> as KeyInit>::new_from_slice(&key).expect("a key of any length")
    };
    let mut body = Bytes(body);
    let hash: [u8; 32] = body.array().ok_or_else(damaged)?;
    if hash != <[u8; 32]>::from(Sha256::digest(plain)) {
        return Err(damaged());
    }
    let tag = body.take(32).ok_or_else(damaged)?;
    let sealed = mac(u64::MAX).chain_update(plain);
    sealed.verify_slice(tag).map_err(|_| wrong_key())?;
    let mut out = Vec::with_capacity(body.0.len());
    for number in 0.. {
        let tag = body.take(32).ok_or_else(damaged)?;
        let len = body.array::<4>().ok_or_else(damaged)?;
        let block = body.take(u32::from_le_bytes(len) as usize).ok_or_else(damaged)?;
        let sealed = mac(number).chain_update(number.to_le_bytes()).chain_update(len);
        sealed.chain_update(block).verify_slice(tag).map_err(|_| damaged())?;
        if block.is_empty() {
            break;
        }
        out.extend_from_slice(block);
    }
    Ok(out)
}

/// Version 3.1: numbered blocks with the SHA-256 of each, the last one empty.
fn hashed_blocks(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Bytes(bytes);
    let mut out = Vec::with_capacity(bytes.0.len());
    for number in 0.. {
        if bytes.u32()? != number {
            return None;
        }
        let hash: [u8; 32] = bytes.array()?;
        let len = bytes.u32()? as usize;
        if len == 0 {
            break;
        }
        let block = bytes.take(len)?;
        if hash != <[u8; 32]>::from(Sha256::digest(block)) {
            return None;
        }
        out.extend_from_slice(block);
    }
    Some(out)
}

fn unpack(header: &Header, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if !header.packed {
        return Ok(bytes);
    }
    gunzip(&bytes, MAX)
        .ok_or_else(damaged)?
        .ok_or_else(super::super::too_big)
}

/// `Some(None)` when there are more than `max` bytes in it.
pub(super) fn gunzip(bytes: &[u8], max: u64) -> Option<Option<Vec<u8>>> {
    let mut out = Vec::new();
    GzDecoder::new(bytes).take(max + 1).read_to_end(&mut out).ok()?;
    Some((out.len() as u64 <= max).then_some(out))
}
