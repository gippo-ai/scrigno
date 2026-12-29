//! The files an exported archive has beside its list of items. They are unpacked one at a time, when an item names one, and
//! never past the limits of the vault: what does not fit is counted as left out.

use crate::vault::{Attachment, MAX_FILE, MAX_TOTAL};
use std::collections::BTreeSet;
use std::io::{Read, Seek};
use zip::ZipArchive;

/// The entries of an archive, whatever it is read from.
trait Entries {
    /// All of an entry, unless it has more than `max` bytes.
    fn read(&mut self, name: &str, max: usize) -> Option<Vec<u8>>;
}

impl<R: Read + Seek> Entries for ZipArchive<R> {
    fn read(&mut self, name: &str, max: usize) -> Option<Vec<u8>> {
        let entry = self.by_name(name).ok().filter(|e| e.size() <= max as u64)?;
        let mut bytes = Vec::new();
        // the size an archive declares is only a claim
        entry.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
        (bytes.len() <= max).then_some(bytes)
    }
}

/// The files not given to an item yet.
pub(super) struct Files<'a> {
    archive: Option<&'a mut dyn Entries>,
    names: BTreeSet<String>,
    room: usize,
}

impl Files<'_> {
    /// Those of a file that has none.
    pub fn none() -> Self {
        Files {
            archive: None,
            names: BTreeSet::new(),
            room: 0,
        }
    }
}

impl<'a> Files<'a> {
    /// The entries of `zip` in the folder `folder`, which ends with a slash.
    pub fn of<R: Read + Seek>(zip: &'a mut ZipArchive<R>, folder: &str) -> Self {
        let all = zip.file_names().filter_map(Result::ok);
        let names = all
            .filter(|n| n.starts_with(folder) && !n.ends_with('/'))
            .map(String::from)
            .collect();
        Files {
            archive: Some(zip),
            names,
            room: MAX_TOTAL,
        }
    }

    /// Take out the entries whose name starts with `start`, in the order of their names. Each comes with the rest of its name;
    /// one that cannot be read or does not fit is `None`.
    pub fn take(&mut self, start: &str) -> Vec<(String, Option<Vec<u8>>)> {
        let found: Vec<String> = self.starting(start).cloned().collect();
        found
            .into_iter()
            .map(|n| {
                self.names.remove(&n);
                let max = self.room.min(MAX_FILE);
                let bytes = self.archive.as_mut().and_then(|a| a.read(&n, max));
                self.room -= bytes.as_ref().map_or(0, Vec::len);
                (n.get(start.len()..).unwrap_or_default().to_string(), bytes)
            })
            .collect()
    }

    fn starting(&self, start: &str) -> impl Iterator<Item = &String> {
        self.names
            .range(start.to_string()..)
            .take_while(move |n| n.starts_with(start))
    }

    /// A folder in `inside` that has something in it still, without the slash.
    pub fn next_folder(&self, inside: &str) -> Option<String> {
        let mut rest = self.starting(inside).filter_map(|n| n.strip_prefix(inside));
        rest.find_map(|n| n.split_once('/').map(|(folder, _)| folder.to_string()))
    }
}

/// Attach what [`Files::take`] gave, under the name `named` if it has one. Returns how many are left out.
pub(super) fn attach(to: &mut Vec<Attachment>, files: Vec<(String, Option<Vec<u8>>)>, named: Option<&str>) -> usize {
    let mut lost = 0;
    for (name, bytes) in files {
        match bytes {
            Some(bytes) => to.push(Attachment::new(named.unwrap_or(&name), bytes)),
            None => lost += 1,
        }
    }
    lost
}
