//! Writes databases for the tests, in the ways the programs do and in some they do not. It shares with the reader only the
//! key derivation and the stream.

use super::super::{cost, key, stream::Protection};
use super::*;
use aes::cipher::{BlockModeEncrypt, KeyIvInit, StreamCipher, block_padding::Pkcs7};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use flate2::{Compression, write::GzEncoder};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256, Sha512};
use std::io::Write;

pub const AES: u128 = 0x31C1F2E6_BF71_4350_BE58_05216AFC5AFF;
pub const CHACHA20: u128 = 0xD6038A2B_8B6F_4CB5_A524_339A31DBB59A;
pub const ARGON2D: u128 = 0xEF636DDF_8C29_444B_91F7_A9A403E30A0C;
pub const ARGON2ID: u128 = 0x9E298B19_56DB_4773_B23D_FC3EC6F0A1E6;
pub const AES_KDF: u128 = 0xC9D9F39A_628A_4460_BF74_0D08C18A4FEA;

pub struct Writer<'a> {
    pub major: u16,
    pub cipher: u128,
    pub kdf: u128,
    pub rounds: u64,
    pub memory: u64,
    pub packed: bool,
    /// 2 is Salsa20, 3 is ChaCha20.
    pub stream: u32,
    pub files: &'a [Vec<u8>],
}

pub const V3: Writer<'static> = Writer {
    major: 3,
    cipher: AES,
    kdf: AES_KDF,
    rounds: 3,
    memory: 0,
    packed: true,
    stream: 2,
    files: &[],
};

pub const V4: Writer<'static> = Writer {
    major: 4,
    kdf: ARGON2D,
    memory: 64 * 1024,
    stream: 3,
    ..V3
};

const SEED: [u8; 32] = [7; 32];
const START: [u8; 32] = [9; 32];

/// Values between `‹` and `›` are written as protected ones: encrypted in the order they come, then in base64.
fn protect(xml: &str, protection: &Protection) -> String {
    let mut stream = protection.start().unwrap();
    let mut out = String::new();
    for (n, part) in xml.split(['‹', '›']).enumerate() {
        if n % 2 == 0 {
            out += part;
            continue;
        }
        let mut value = part.replace("&lt;", "<").replace("&amp;", "&").into_bytes();
        stream.apply(&mut value).unwrap();
        out += &B64.encode(value);
    }
    out
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut gz = GzEncoder::new(vec![], Compression::default());
    gz.write_all(bytes).unwrap();
    gz.finish().unwrap()
}

fn sha(parts: &[&[u8]]) -> [u8; 32] {
    Sha256::digest(parts.concat()).into()
}

impl Writer<'_> {
    fn dictionary(&self) -> Vec<u8> {
        let mut out = vec![0, 1];
        let mut put = |kind: u8, name: &str, value: &[u8]| {
            out.push(kind);
            out.extend((name.len() as u32).to_le_bytes());
            out.extend(name.as_bytes());
            out.extend((value.len() as u32).to_le_bytes());
            out.extend(value);
        };
        put(0x42, "$UUID", &self.kdf.to_be_bytes());
        put(0x42, "S", &[5; 32]);
        if self.kdf == AES_KDF {
            put(0x05, "R", &self.rounds.to_le_bytes());
        } else {
            put(0x04, "V", &0x13_u32.to_le_bytes());
            put(0x05, "I", &self.rounds.to_le_bytes());
            put(0x05, "M", &self.memory.to_le_bytes());
            put(0x04, "P", &2_u32.to_le_bytes());
        }
        out.push(0);
        out
    }

    fn header(&self, iv: &[u8]) -> Vec<u8> {
        let mut out = vec![];
        out.extend(0x9AA2_D903_u32.to_le_bytes());
        out.extend(0xB54B_FB67_u32.to_le_bytes());
        out.extend(1_u16.to_le_bytes());
        out.extend(self.major.to_le_bytes());
        let mut put = |id: u8, value: &[u8]| {
            out.push(id);
            if self.major == 4 {
                out.extend((value.len() as u32).to_le_bytes());
            } else {
                out.extend((value.len() as u16).to_le_bytes());
            }
            out.extend(value);
        };
        put(2, &self.cipher.to_be_bytes());
        put(3, &u32::from(self.packed).to_le_bytes());
        put(4, &SEED);
        put(7, iv);
        if self.major == 4 {
            put(11, &self.dictionary());
        } else {
            put(5, &[5; 32]);
            put(6, &self.rounds.to_le_bytes());
            put(8, b"stream key");
            put(9, &START);
            put(10, &self.stream.to_le_bytes());
        }
        put(0, b"\r\n\r\n");
        out
    }

    /// As much of a file as is read before the password is asked.
    pub fn header_alone(&self) -> Vec<u8> {
        self.header(&[3; 16])
    }

    /// A file with these contents. `{HASH}` in them stands for the hash of the header.
    pub fn file(&self, keys: &Keys, xml: &str) -> Vec<u8> {
        let iv = vec![3; if self.cipher == AES { 16 } else { 12 }];
        let header = self.header(&iv);
        let xml = xml.replace("{HASH}", &B64.encode(sha(&[&header])));
        let xml = protect(&xml, &Protection::new(self.stream, b"stream key").unwrap());
        let mut inside = vec![];
        if self.major == 4 {
            let mut put = |id: u8, value: &[u8]| {
                inside.push(id);
                inside.extend((value.len() as u32).to_le_bytes());
                inside.extend(value);
            };
            put(1, &self.stream.to_le_bytes());
            put(2, b"stream key");
            for file in self.files {
                put(3, &[&[1][..], file].concat());
            }
            put(0, &[]);
        }
        inside.extend(xml.as_bytes());
        if self.packed {
            inside = gzip(&inside);
        }
        let cost = super::super::header::Header::read(&header).unwrap().cost;
        let derived = cost::derive(&cost, &key::composites(keys).unwrap()[0]).unwrap();
        let key = sha(&[&SEED, &*derived]);
        if self.major == 4 {
            let sealed = self.encrypt(&key, &iv, inside);
            return sealed_blocks(header, &derived, &sealed);
        }
        let mut blocks = START.to_vec();
        for (n, block) in inside.chunks(700).chain([&[][..]]).enumerate() {
            blocks.extend((n as u32).to_le_bytes());
            blocks.extend(if block.is_empty() { [0; 32] } else { sha(&[block]) });
            blocks.extend((block.len() as u32).to_le_bytes());
            blocks.extend(block);
        }
        [header, self.encrypt(&key, &iv, blocks)].concat()
    }

    fn encrypt(&self, key: &[u8; 32], iv: &[u8], mut bytes: Vec<u8>) -> Vec<u8> {
        if self.cipher == CHACHA20 {
            let mut cipher = chacha20::ChaCha20::new_from_slices(key, iv).unwrap();
            cipher.apply_keystream(&mut bytes);
            return bytes;
        }
        let len = bytes.len();
        bytes.resize(len + 16, 0);
        let cipher = cbc::Encryptor::<aes::Aes256>::new_from_slices(key, iv).unwrap();
        cipher.encrypt_padded::<Pkcs7>(&mut bytes, len).unwrap().to_vec()
    }
}

fn sealed_blocks(header: Vec<u8>, derived: &[u8; 32], sealed: &[u8]) -> Vec<u8> {
    let base = Sha512::digest([&SEED[..], derived, &[1]].concat());
    let mac = |n: u64, parts: &[&[u8]]| {
        let key = Sha512::digest([&n.to_le_bytes()[..], &base].concat());
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&key).unwrap();
        mac.update(&parts.concat());
        mac.finalize().into_bytes()
    };
    let mut out = [&header[..], &sha(&[&header]), &mac(u64::MAX, &[&header])].concat();
    for (n, block) in sealed.chunks(700).chain([&[][..]]).enumerate() {
        let (n, len) = (n as u64, (block.len() as u32).to_le_bytes());
        out.extend(mac(n, &[&n.to_le_bytes(), &len, block]));
        out.extend(len);
        out.extend(block);
    }
    out
}
