//! Adding what was read to the vault: into vaults of the same name, and never the same item or passkey twice.

use super::Found;
use crate::vault::{Category, Item, Passkey, VaultData};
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
}

/// What makes two items the same one. Where it is kept, when it was made, its tags and its star do not; nor do its
/// passkeys, which are added to the one that is there.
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

/// What a site tells a passkey by.
fn name(p: &Passkey) -> (String, String) {
    (p.rp_id.clone(), p.id.clone())
}

fn account(p: &Passkey) -> (String, String) {
    (p.rp_id.clone(), p.user_handle.clone())
}

/// Of the passkeys each of these accounts has, the newest is in use and the others were replaced, wherever they came from.
fn settle(data: &mut VaultData, accounts: &HashSet<(String, String)>) {
    let mut newest: HashMap<(String, String), &mut Passkey> = HashMap::new();
    let live = data.items.iter_mut().filter(|i| i.trashed_at.is_none());
    for p in live.flat_map(|i| &mut i.passkeys) {
        let of = account(p);
        if !accounts.contains(&of) {
            continue;
        }
        p.replaced = true;
        match newest.get(&of) {
            Some(n) if n.created > p.created => {}
            _ => {
                newest.insert(of, p);
            }
        }
    }
    newest.into_values().for_each(|p| p.replaced = false);
}

/// Add every item of `found` that is not there yet. With `keep_vaults` each goes into the vault named like its own, made
/// when there is none; otherwise, or when the file has no vaults, into the vault `into`. An item that is there gets the
/// passkeys it lacks: versions before this one left them out.
pub fn add(data: &mut VaultData, found: Found, into: &str, keep_vaults: bool) -> Added {
    let live = || data.items.iter().enumerate().filter(|(_, i)| i.trashed_at.is_none());
    let mut there: HashMap<[u8; 32], usize> = HashMap::new();
    for (at, item) in live() {
        there.entry(content(item)).or_insert(at);
    }
    let mut kept: HashSet<_> = live().flat_map(|(_, i)| &i.passkeys).map(name).collect();
    let mut accounts = HashSet::new();
    let mut added = Added::default();
    for group in found.groups {
        let mut new: Vec<Item> = Vec::new();
        for mut item in group.items {
            let at = there.get(&content(&item)).copied();
            // a passkey works in a login only
            let at = at.filter(|at| item.passkeys.is_empty() || data.items[*at].category == Category::Login);
            if item.trashed_at.is_none() || at.is_some() {
                item.passkeys.retain(|p| kept.insert(name(p)));
            }
            added.passkeys += item.passkeys.len();
            accounts.extend(item.passkeys.iter().map(account));
            let Some(at) = at else {
                new.push(item);
                continue;
            };
            added.already += 1;
            if !item.passkeys.is_empty() {
                data.items[at].passkeys.append(&mut item.passkeys);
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
    settle(data, &accounts);
    added
}
