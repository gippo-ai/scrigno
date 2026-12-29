//! Moving in from another password manager: read the file it exports, then add what is in it to the vault.
//!
//! Reading never touches the vault: it gives a [`Found`], which the person sees summed up before anything is added. The
//! file is untrusted input, bounded in size, and what cannot be kept is counted and said, never dropped in silence.

mod bitwarden;
mod files;
mod item;
mod merge;
mod onepux;
mod passkey;
#[cfg(test)]
mod tests;

pub use bitwarden::FILES as BITWARDEN_FILES;
pub use merge::Added;

use crate::vault::{Item, csv};
use files::Files;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;
use zeroize::Zeroizing;

/// The most text read from a file. A vault itself may take 256 MiB; a thousand logins take about one.
const MAX: u64 = 64 * 1024 * 1024;

/// Which kind of file it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    OnePassword,
    Bitwarden,
    Csv,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::OnePassword => "1Password (1PUX)",
            Source::Bitwarden => "Bitwarden (JSON)",
            Source::Csv => "CSV",
        }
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
    /// SSH keys of a kind the agent cannot use: kept as secure notes.
    pub keys: usize,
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

fn unreadable() -> String {
    t!(
        "This file is not an export Scrigno can read: use 1PUX, unencrypted Bitwarden JSON or CSV",
        "Questo file non è un'esportazione che Scrigno sa leggere: usa 1PUX, JSON di Bitwarden non cifrato o CSV"
    )
    .into()
}

fn too_big() -> String {
    t!("This file is too large", "Questo file è troppo grande").into()
}

/// Everything in `r`, unless it is longer than `MAX`.
fn read_bounded(r: impl Read) -> Result<Zeroizing<Vec<u8>>, String> {
    let mut bytes = Zeroizing::new(Vec::new());
    r.take(MAX + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX {
        return Err(too_big());
    }
    Ok(bytes)
}

/// Read an exported file. Its kind is told from what is in it, not from its name.
pub fn read(path: &Path) -> Result<Found, String> {
    // asked before opening it: a named pipe would keep the window waiting for ever
    if !std::fs::metadata(path).map_err(|e| e.to_string())?.is_file() {
        return Err(unreadable());
    }
    read_from(File::open(path).map_err(|e| e.to_string())?)
}

pub(crate) fn read_from(mut file: impl Read + Seek) -> Result<Found, String> {
    let mut start = [0; 4];
    let n = file.read(&mut start).map_err(|e| e.to_string())?;
    file.rewind().map_err(|e| e.to_string())?;
    if start.get(..n) == Some(b"PK\x03\x04") {
        return read_zip(file);
    }
    let bytes = read_bounded(file)?;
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
fn read_zip(file: impl Read + Seek) -> Result<Found, String> {
    let mut zip = zip::ZipArchive::new(file).map_err(|_| unreadable())?;
    let mut entry = |name: &str| zip.by_name(name).ok().map(read_bounded);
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
}

pub use merge::add;
