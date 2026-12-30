//! Adding what was read to the vault: into vaults of the same name, and never the same item or passkey twice.

use super::Found;
use super::item::in_one_line;
use crate::vault::{Attachment, Category, Item, MAX_TOTAL, Passkey, VaultData};
use std::collections::{HashMap, HashSet};

/// What came of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub items: usize,
    /// Left alone: an item just like it is in the vault.
    pub already: usize,
    /// Vaults made for them.
    pub vaults: usize,
    /// Passkeys, in new logins and in those that were there.
    pub passkeys: usize,
    /// Attached files, in new items and in those that were there.
    pub files: usize,
    /// Attached files there is no room for.
    pub no_room: usize,
}

/// What makes two items the same one. Where it is kept, when it was made, its tags and its star do not; nor do its
/// passkeys and files, which are added to the one that is there.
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
    // not the label: the template's are in the language of the day the item was made. Nor the order: a file has its own
    let mut values: Vec<&str> = i
        .fields
        .iter()
        .map(|f| f.value.as_str())
        .filter(|v| !v.is_empty())
        .collect();
    values.sort_unstable();
    for value in values {
        part(value);
    }
    hash.finalize().into()
}

/// What a site tells a passkey by.
fn name(p: &Passkey) -> (String, String) {
    (p.rp_id.clone(), p.id.clone())
}

/// Add every item of `found` that is not there yet. With `keep_vaults` each goes into the vault named like its own, made
/// when there is none; otherwise, or when the file has no vaults, into the vault `into`. An item that is there gets the
/// passkeys and the files it lacks: earlier versions left them out.
pub fn add(data: &mut VaultData, found: Found, into: &str, keep_vaults: bool) -> Added {
    let live = || data.items.iter().enumerate().filter(|(_, i)| i.trashed_at.is_none());
    let mut there: HashMap<[u8; 32], usize> = HashMap::new();
    for (at, item) in live() {
        there.entry(content(item)).or_insert(at);
    }
    let mut kept: HashSet<_> = live().flat_map(|(_, i)| &i.passkeys).map(name).collect();
    let mut accounts = HashSet::new();
    let mut added = Added::default();
    let mut room = MAX_TOTAL.saturating_sub(data.attached());
    for group in found.groups {
        let mut new: Vec<Item> = Vec::new();
        for mut item in group.items {
            // an identity that an earlier version took from the same file has its address in one line
            let at = there.get(&content(&item)).copied();
            let at = at.or_else(|| {
                in_one_line(&item)
                    .iter()
                    .find_map(|old| there.get(&content(old)).copied())
            });
            // a passkey works in a login only
            let at = at.filter(|at| item.passkeys.is_empty() || data.items[*at].category == Category::Login);
            if item.trashed_at.is_none() || at.is_some() {
                item.passkeys.retain(|p| kept.insert(name(p)));
            }
            added.passkeys += item.passkeys.len();
            let has: &[Attachment] = at.map_or(&[], |at| &data.items[at].attachments);
            // whatever it is called: in an archive two files cannot have one name
            item.attachments.retain(|a| !has.iter().any(|b| a.content == b.content));
            item.attachments.retain(|a| {
                let fits = a.size() <= room;
                room -= if fits { a.size() } else { 0 };
                added.files += usize::from(fits);
                added.no_room += usize::from(!fits);
                fits
            });
            accounts.extend(item.passkeys.iter().map(Passkey::of_account));
            let Some(at) = at else {
                new.push(item);
                continue;
            };
            added.already += 1;
            if !item.passkeys.is_empty() || !item.attachments.is_empty() {
                data.items[at].passkeys.append(&mut item.passkeys);
                data.items[at].attachments.append(&mut item.attachments);
                data.items[at].updated = crate::time::now();
            }
        }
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
    data.settle_passkeys(&accounts);
    added
}
