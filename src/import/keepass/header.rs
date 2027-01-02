//! The start of a database, in plain text: how the rest is encrypted, and what a key costs.

use super::cost::Cost;
use super::stream::Protection;
use super::{Bytes, SIGNATURE, damaged, unsupported};

/// What encrypts the contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cipher {
    /// AES-256 in CBC mode, with PKCS #7 padding.
    Aes,
    ChaCha20,
}

/// Before version 4: what the header says of the contents, which in version 4 is encrypted with them.
pub(super) struct Old {
    pub protection: Protection,
    /// The contents start with these bytes if the key is right.
    pub start: [u8; 32],
}

pub(super) struct Header {
    pub cipher: Cipher,
    /// The contents are packed with gzip.
    pub packed: bool,
    pub seed: [u8; 32],
    pub iv: Vec<u8>,
    pub cost: Cost,
    pub old: Option<Old>,
    /// How many bytes of the file it takes.
    pub len: usize,
}

/// The second signature of version 2 and later, of its first drafts, and of KeePass 1.
const KDBX: u32 = 0xB54B_FB67;
const DRAFT: u32 = 0xB54B_FB66;
const KDB: u32 = 0xB54B_FB65;

const AES: u128 = 0x31C1F2E6_BF71_4350_BE58_05216AFC5AFF;
const CHACHA20: u128 = 0xD6038A2B_8B6F_4CB5_A524_339A31DBB59A;
const TWOFISH: u128 = 0xAD68F29F_576F_4BB9_A36A_D47AF965346C;

/// The fields of the header, as far as they are needed.
#[derive(Default)]
struct Fields<'a> {
    cipher: Option<&'a [u8]>,
    packing: Option<&'a [u8]>,
    seed: Option<&'a [u8]>,
    iv: Option<&'a [u8]>,
    cost: Option<&'a [u8]>,
    // version 3.1
    cost_seed: Option<&'a [u8]>,
    rounds: Option<&'a [u8]>,
    stream_key: Option<&'a [u8]>,
    start: Option<&'a [u8]>,
    stream: Option<&'a [u8]>,
}

impl Header {
    pub fn sample() -> Header {
        Header {
            cipher: Cipher::Aes,
            packed: false,
            seed: [0; 32],
            iv: vec![],
            cost: Cost::Aes {
                seed: [0; 32],
                rounds: 0,
            },
            old: None,
            len: 0,
        }
    }

    pub fn read(file: &[u8]) -> Result<Header, String> {
        let mut bytes = Bytes(file);
        let (first, second) = (bytes.u32(), bytes.u32());
        if first != Some(SIGNATURE) {
            return Err(damaged());
        }
        match second {
            Some(KDBX) => {}
            Some(KDB | DRAFT) => {
                return Err(unsupported(t!(
                    "it is of version 1. Open it in KeePass or KeePassXC and save it as .kdbx",
                    "è della versione 1. Aprilo in KeePass o KeePassXC e salvalo come .kdbx"
                )));
            }
            _ => return Err(damaged()),
        }
        let (_minor, major) = (bytes.u16().ok_or_else(damaged)?, bytes.u16().ok_or_else(damaged)?);
        if !(2..=4).contains(&major) {
            return Err(unsupported(&tf!(
                "version {major} of the format is not known",
                "la versione {major} del formato non è conosciuta"
            )));
        }
        let new = major == 4;
        let fields = fields(&mut bytes, new).ok_or_else(damaged)?;
        let len = file.len() - bytes.0.len();
        header(&fields, new, len)
    }
}

/// The list of fields: a number, a length and a value each, the number 0 at the end.
fn fields<'a>(bytes: &mut Bytes<'a>, new: bool) -> Option<Fields<'a>> {
    let mut found = Fields::default();
    loop {
        let [id] = bytes.array()?;
        let len = if new {
            bytes.u32()? as usize
        } else {
            usize::from(bytes.u16()?)
        };
        let value = Some(bytes.take(len)?);
        match id {
            0 => return Some(found),
            2 => found.cipher = value,
            3 => found.packing = value,
            4 => found.seed = value,
            5 => found.cost_seed = value,
            6 => found.rounds = value,
            7 => found.iv = value,
            8 => found.stream_key = value,
            9 => found.start = value,
            10 => found.stream = value,
            11 => found.cost = value,
            // a comment, and what a plug-in keeps there
            _ => {}
        }
    }
}

fn header(f: &Fields, new: bool, len: usize) -> Result<Header, String> {
    let cipher = match f.cipher.and_then(|c| c.try_into().ok()).map(u128::from_be_bytes) {
        Some(AES) => Cipher::Aes,
        Some(CHACHA20) => Cipher::ChaCha20,
        Some(TWOFISH) => {
            return Err(unsupported(t!(
                "it is encrypted with Twofish. Change it to AES in the database settings of the other program",
                "è cifrato con Twofish. Passa ad AES nelle impostazioni dell'archivio dell'altro programma"
            )));
        }
        Some(_) => {
            return Err(unsupported(t!(
                "its cipher is not known",
                "la sua cifratura non è conosciuta"
            )));
        }
        None => return Err(damaged()),
    };
    let iv = f.iv.ok_or_else(damaged)?.to_vec();
    let right = match cipher {
        Cipher::Aes => 16,
        Cipher::ChaCha20 => 12,
    };
    if iv.len() != right {
        return Err(damaged());
    }
    let packed = match f.packing.and_then(number) {
        Some(0) => false,
        Some(1) => true,
        _ => return Err(damaged()),
    };
    let (cost, old) = if new {
        (Cost::read(f.cost.ok_or_else(damaged)?)?, None)
    } else {
        let rounds = f.rounds.and_then(|r| r.try_into().ok()).map(u64::from_le_bytes);
        let cost = Cost::aes(f.cost_seed, rounds)?;
        let kind = f.stream.and_then(number).ok_or_else(damaged)?;
        let old = Old {
            protection: Protection::new(kind, f.stream_key.ok_or_else(damaged)?)?,
            start: array(f.start)?,
        };
        (cost, Some(old))
    };
    Ok(Header {
        cipher,
        packed,
        seed: array(f.seed)?,
        iv,
        cost,
        old,
        len,
    })
}

fn number(bytes: &[u8]) -> Option<u32> {
    bytes.try_into().ok().map(u32::from_le_bytes)
}

fn array<const N: usize>(bytes: Option<&[u8]>) -> Result<[u8; N], String> {
    bytes.and_then(|b| b.try_into().ok()).ok_or_else(damaged)
}
