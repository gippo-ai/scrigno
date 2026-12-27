//! Adding what was read to the vault: into vaults of the same name, and never the same item twice.

use super::Found;
use crate::vault::{Item, VaultData};
use std::collections::HashSet;

/// What came of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub items: usize,
    /// Left alone: an item just like it is in the vault.
    pub already: usize,
    /// Vaults made for them.
    pub vaults: usize,
}

/// What makes two items the same one. Where it is kept, when it was made, its tags and its star do not.
fn content(i: &Item) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut part = |s: &str| {
        // the length first, so that no two lists of parts read the same
        hash.update((s.len() as u64).to_be_bytes());
        hash.update(s.as_bytes());
    };
    for s in [&i.title, &i.username, &i.password, &i.otp, &i.notes] {
        part(s);
    }
    let key = i.ssh.as_ref().map(|k| k.private_key.as_str());
    part(key.unwrap_or(""));
    for url in i.urls.iter().filter(|u| !u.is_empty()) {
        part(url);
    }
    part("");
    for f in i.fields.iter().filter(|f| !f.value.is_empty()) {
        // not the label: the template's are in the language of the day the item was made
        part(&f.value);
    }
    hash.finalize().into()
}

/// Add every item of `found` that is not there yet. With `keep_vaults` each goes into the vault named like its own, made
/// when there is none; otherwise, or when the file has no vaults, into the vault `into`.
pub fn add(data: &mut VaultData, found: Found, into: &str, keep_vaults: bool) -> Added {
    let there: HashSet<[u8; 32]> = data
        .items
        .iter()
        .filter(|i| i.trashed_at.is_none())
        .map(content)
        .collect();
    let mut added = Added::default();
    for group in found.groups {
        let new: Vec<Item> = group
            .items
            .into_iter()
            .filter(|i| {
                let known = there.contains(&content(i));
                added.already += usize::from(known);
                !known
            })
            .collect();
        if new.is_empty() {
            continue;
        }
        let vault = if !keep_vaults || group.name.is_empty() {
            into.to_string()
        } else if let Some(v) = data.vaults.iter().find(|v| v.name == group.name) {
            v.id.clone()
        } else {
            added.vaults += 1;
            data.add_vault(&group.name)
        };
        added.items += new.len();
        data.items.extend(new.into_iter().map(|mut i| {
            i.vault.clone_from(&vault);
            i
        }));
    }
    added
}
