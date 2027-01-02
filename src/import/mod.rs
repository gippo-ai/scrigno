//! Moving in from another password manager: read the file it exports, or its own if that is a KeePass database, then add what is in it to the vault.
//!
//! Reading never touches the vault: it gives a [`Found`], which the person sees summed up before anything is added. The
//! file is untrusted input, bounded in size, and what cannot be kept is counted and said, never dropped in silence.

mod bitwarden;
mod files;
mod item;
mod keepass;
mod merge;
mod onepux;
mod passkey;
#[cfg(test)]
mod tests;

pub use bitwarden::FILES as BITWARDEN_FILES;
pub use keepass::{Keys, Locked};
pub use merge::Added;

use crate::vault::{Item, csv};
use files::Files;
use std::fs::File;
use std::io::{self, Read as _, Seek};
use std::path::Path;
use zeroize::Zeroizing;

/// The most text read from a file. A vault itself may take 256 MiB; a thousand logins take about one.
const MAX: u64 = 64 * 1024 * 1024;

/// Which kind of file it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    OnePassword,
    Bitwarden,
    KeePass,
    Csv,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::OnePassword => "1Password (1PUX)",
            Source::Bitwarden => "Bitwarden (JSON)",
            Source::KeePass => "KeePass (KDBX)",
            Source::Csv => "CSV",
        }
    }

    /// Whether the file holds its secrets in plain text, made only to be imported.
    pub fn is_plain(self) -> bool {
        self != Source::KeePass
    }
}

/// The items of one vault of the file.
pub struct Group {
    /// The vault's name there; empty when the file has no vaults.
    pub name: String,
    pub items: Vec<Item>,
}

/// What Scrigno has no place for, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// Documents and attached files that are missing or do not fit.
    pub files: usize,
    /// Passkeys of a kind Scrigno cannot use, or that the file does not give whole.
    pub passkeys: usize,
    /// SSH keys the agent cannot use: kept as they are, in a secure note or in the item they are attached to.
    pub keys: usize,
    /// Items in the recycle bin of a KeePass database.
    pub binned: usize,
}

/// What a file holds.
pub struct Found {
    pub source: Source,
    pub groups: Vec<Group>,
    pub left_out: LeftOut,
}

impl Found {
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.groups.iter().flat_map(|g| &g.items)
    }

    pub fn passkeys(&self) -> usize {
        self.items().map(|i| i.passkeys.len()).sum()
    }

    pub fn files(&self) -> usize {
        self.items().map(|i| i.attachments.len()).sum()
    }
}

/// A file just read.
pub enum Read {
    Found(Found),
    /// A KeePass database, which needs its key.
    Locked(Locked),
}

fn unreadable() -> String {
    t!(
        "This file is not one Scrigno can import: use 1PUX, unencrypted Bitwarden JSON, a KeePass database (.kdbx) or CSV",
        "Questo file non è tra quelli che Scrigno sa importare: usa 1PUX, JSON di Bitwarden non cifrato, un archivio di \
         KeePass (.kdbx) o CSV"
    )
    .into()
}

fn too_big() -> String {
    t!("This file is too large", "Questo file è troppo grande").into()
}

/// Everything in `r`, unless it is longer than `max`.
fn read_bounded(r: impl io::Read, max: u64) -> Result<Zeroizing<Vec<u8>>, String> {
    let mut bytes = Zeroizing::new(Vec::new());
    r.take(max + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err(too_big());
    }
    Ok(bytes)
}

/// Its first four bytes, or as many as there are.
fn start(file: &mut (impl io::Read + Seek)) -> Result<Vec<u8>, String> {
    let mut start = Vec::new();
    file.take(4).read_to_end(&mut start).map_err(|e| e.to_string())?;
    file.rewind().map_err(|e| e.to_string())?;
    Ok(start)
}

fn open(path: &Path) -> Result<File, String> {
    // asked before opening it: a named pipe would keep the window waiting for ever
    if !std::fs::metadata(path).map_err(|e| e.to_string())?.is_file() {
        return Err(unreadable());
    }
    File::open(path).map_err(|e| e.to_string())
}

/// Read a file to import. Its kind is told from what is in it, not from its name.
pub fn read(path: &Path) -> Result<Read, String> {
    let mut file = open(path)?;
    if keepass::is_one(&start(&mut file)?) {
        let mut bytes = read_bounded(file, keepass::MAX)?;
        return Locked::new(std::mem::take(&mut *bytes)).map(Read::Locked);
    }
    read_from(file).map(Read::Found)
}

/// What is in a key file. It can be any file, but a key is small: past this it is the wrong one.
pub fn read_key_file(path: &Path) -> Result<Zeroizing<Vec<u8>>, String> {
    read_bounded(open(path)?, MAX)
}

pub(crate) fn read_from(mut file: impl io::Read + Seek) -> Result<Found, String> {
    if start(&mut file)? == b"PK\x03\x04" {
        return read_zip(file);
    }
    let bytes = read_bounded(file, MAX)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| unreadable())?;
    // some programs start a UTF-8 file with this mark
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim_start().starts_with('{') {
        return bitwarden::read(text, Files::none());
    }
    let items = csv::items_from_csv(text, "");
    if items.is_empty() {
        return Err(unreadable());
    }
    let name = String::new();
    Ok(Found {
        source: Source::Csv,
        groups: vec![Group { name, items }],
        left_out: LeftOut::default(),
    })
}

/// A 1PUX file is an archive with `export.data` in it; Bitwarden's export with attachments has `data.json`. Beside
/// that one only the files its items name are unpacked, in memory.
fn read_zip(file: impl io::Read + Seek) -> Result<Found, String> {
    let mut zip = zip::ZipArchive::new(file).map_err(|_| unreadable())?;
    let mut entry = |name: &str| zip.by_name(name).ok().map(|e| read_bounded(e, MAX));
    let (onepux, bitwarden) = (entry("export.data"), entry("data.json"));
    let text = |bytes: &[u8]| {
        String::from_utf8(bytes.to_vec())
            .map(Zeroizing::new)
            .map_err(|_| unreadable())
    };
    if let Some(data) = onepux {
        return onepux::read(&text(&data?)?, Files::of(&mut zip, "files/"));
    }
    if let Some(data) = bitwarden {
        return bitwarden::read(&text(&data?)?, Files::of(&mut zip, bitwarden::FILES));
    }
    Err(unreadable())
}

/// Any bytes as a file to import.
#[cfg(fuzzing)]
pub fn fuzz(data: &[u8]) {
    let _ = read_from(std::io::Cursor::new(data));
    let text = String::from_utf8_lossy(data);
    for found in [
        onepux::read(&text, Files::none()),
        bitwarden::read(&text, Files::none()),
    ]
    .into_iter()
    .flatten()
    {
        check(found);
    }
}

/// Any bytes as a KeePass database, or what is inside one.
#[cfg(fuzzing)]
pub fn fuzz_keepass(data: &[u8]) {
    if let Some(found) = keepass::fuzz(data) {
        check(found);
    }
}

/// What was read is added to a vault, and nothing of it is lost on the way.
#[cfg(fuzzing)]
fn check(found: Found) {
    let mut vault = crate::vault::VaultData::new("fuzz");
    let into = vault.vaults[0].id.clone();
    let count = found.items().count();
    let passkeys: Vec<String> = found.items().flat_map(|i| &i.passkeys).map(|p| p.id.clone()).collect();
    let files = found.files();
    let added = merge::add(&mut vault, found, &into, true);
    assert!(added.files <= files, "a file came from nowhere");
    assert_eq!(added.items + added.already, count, "an item was lost without a word");
    let there: std::collections::HashSet<_> = vault.items.iter().flat_map(|i| &i.passkeys).map(|p| &p.id).collect();
    assert!(
        passkeys.iter().all(|id| there.contains(id)),
        "a passkey was lost without a word"
    );
}

pub use merge::add;
