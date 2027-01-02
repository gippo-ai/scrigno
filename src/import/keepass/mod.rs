//! KeePass databases (`.kdbx`), versions 2 to 4: the one file to import that is encrypted, and never written out in plain text.
//!
//! The format is described at <https://keepass.info/help/kb/kdbx.html>. `header` is read before anything is asked, so that a
//! file that cannot be opened is refused before the person types its password; `key` and `cost` turn what they type into a
//! key; `seal` takes the encryption off; `xml` gives the contents with their protected values, and `entry` makes items of them.

mod agent;
mod codes;
mod cost;
mod entry;
mod header;
mod key;
mod refs;
mod seal;
mod stream;
#[cfg(test)]
mod tests;
mod xml;

pub(super) use entry::Value;

use super::Found;
use header::Header;
use zeroize::Zeroizing;

/// The most bytes in the file, and in what is packed in it. Attached files are inside, all of them, however few will fit.
pub(super) const MAX: u64 = 256 * 1024 * 1024;

/// What every database of KeePass starts with, those of version 1 too.
const SIGNATURE: u32 = 0x9AA2_D903;

/// What opens a database: either, or both.
#[derive(Default)]
pub struct Keys {
    pub password: Zeroizing<String>,
    /// What is in the key file.
    pub key_file: Option<Zeroizing<Vec<u8>>>,
}

/// A database that was read but not opened yet.
pub struct Locked {
    header: Header,
    file: Vec<u8>,
}

/// Whether a file that starts like this is one.
pub(super) fn is_one(start: &[u8]) -> bool {
    start == SIGNATURE.to_le_bytes()
}

impl Locked {
    pub(super) fn new(file: Vec<u8>) -> Result<Self, String> {
        let header = Header::read(&file)?;
        Ok(Locked { header, file })
    }

    /// One with nothing in it, for the check picture.
    pub fn sample() -> Self {
        Locked {
            header: Header::sample(),
            file: vec![],
        }
    }

    /// Open it and read what is in it. Slow on purpose: the file says how much work a guess must cost.
    pub fn open(&self, keys: &Keys) -> Result<Found, String> {
        let mut opened = Err(wrong_key());
        for composite in key::composites(keys)? {
            let key = cost::derive(&self.header.cost, &composite)?;
            opened = seal::open(&self.header, &self.file, &key);
            if !matches!(&opened, Err(e) if *e == wrong_key()) {
                break;
            }
        }
        entry::found(opened?)
    }
}

fn damaged() -> String {
    t!(
        "This KeePass database is damaged",
        "Questo archivio di KeePass è danneggiato"
    )
    .into()
}

fn wrong_key() -> String {
    t!(
        "Wrong password or key file. Scrigno cannot open a database that also needs a hardware key (YubiKey) or the Windows account",
        "Password o file chiave errati. Scrigno non può aprire un archivio che richiede anche una chiave hardware (YubiKey) o \
         l'account di Windows"
    )
    .into()
}

/// A kind of database, or a part of it, that Scrigno does not read.
fn unsupported(what: &str) -> String {
    tf!(
        "Scrigno cannot open this KeePass database: {what}",
        "Scrigno non può aprire questo archivio di KeePass: {what}"
    )
}

/// Bytes taken from the front. `None` when there are not enough of them.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }
}

/// Any bytes as a database, and as what is inside one: behind the encryption a fuzzer would never get.
#[cfg(fuzzing)]
pub(super) fn fuzz(data: &[u8]) -> Option<Found> {
    let (kind, rest) = data.split_first()?;
    let contents = match kind {
        b'4' => seal::Contents::with_files_before(rest.to_vec()),
        b'3' => {
            let none = stream::Protection::new(stream::Protection::NONE, &[]).ok()?;
            Ok(seal::Contents::with_files_inside(rest.to_vec(), none, None))
        }
        _ => {
            let keys = Keys {
                password: Zeroizing::new("fuzz".into()),
                key_file: None,
            };
            let _ = key::from_file(rest);
            return Locked::new(rest.to_vec()).and_then(|l| l.open(&keys)).ok();
        }
    };
    contents.and_then(entry::found).ok()
}
