//! Noticing what changed between two saves, so that two copies of a vault can be merged later.
//!
//! Every save compares the contents with those of the save before. An item that is new or different gets the time, and what
//! is gone leaves its identifier and the time. It is done here, once, and not where each change is made: a place that
//! forgot would make a merge bring an old version back.
//!
//! A version that does not know these marks drops them. Nothing is lost by that: a merge then goes by the date an item was
//! edited, and may show again something that was deleted.

use super::{Item, VaultData, VaultInfo};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// The most deletions remembered. The oldest go first.
const KEEP: usize = 10_000;

/// Something deleted for good: an item, a passkey, an attached file or a vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Removed {
    pub id: String,
    pub at: i64,
}

/// The state of the contents at a save.
#[derive(Default)]
pub(super) struct Saved {
    items: HashMap<String, [u8; 32]>,
    vaults: HashMap<String, [u8; 32]>,
    /// Every identifier there was, with the time its deletion counts from when that is not the moment it is noticed.
    /// The trash empties itself after a month: what counts for an item in it is when it was put there, so that one
    /// taken out again in another copy meanwhile is not lost.
    ids: HashMap<String, Option<i64>>,
}

struct Hasher(Sha256);

impl std::io::Write for Hasher {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Everything in `of`, as it would be written. It goes straight into the hash, so no copy of a secret is made.
pub(super) fn state(of: &impl Serialize) -> [u8; 32] {
    let mut hash = Hasher(Sha256::new());
    serde_json::to_writer(&mut hash, of).expect("contents are always written");
    hash.0.finalize().into()
}

impl Saved {
    pub(super) fn of(data: &VaultData) -> Self {
        let items = data.items.iter().flat_map(|i| {
            let at = i.trashed_at.map(|_| i.changed());
            parts(i).chain([&i.id]).map(move |id| (id.clone(), at))
        });
        Saved {
            ids: items.chain(data.vaults.iter().map(|v| (v.id.clone(), None))).collect(),
            items: data.items.iter().map(|i| (i.id.clone(), state(i))).collect(),
            vaults: data.vaults.iter().map(|v| (v.id.clone(), state(v))).collect(),
        }
    }

    /// Mark in `data` what is not as it was here. Gives what the marks were, for a save that fails.
    pub(super) fn mark(&self, data: &mut VaultData, now: i64) -> Marks {
        let before = Marks {
            items: data.items.iter().map(|i| i.touched).collect(),
            vaults: data.vaults.iter().map(|v| v.touched).collect(),
            removed: data.removed.clone(),
        };
        let changed = |i: &&mut Item| self.items.get(&i.id) != Some(&state(*i));
        data.items.iter_mut().filter(changed).for_each(|i| i.touched = now);
        let changed = |v: &&mut VaultInfo| self.vaults.get(&v.id) != Some(&state(*v));
        data.vaults.iter_mut().filter(changed).for_each(|v| v.touched = now);

        let there = ids(data);
        // what came back is not deleted
        let mut removed = std::mem::take(&mut data.removed);
        removed.retain(|r| !there.contains(&r.id));
        let known: HashSet<&String> = removed.iter().map(|r| &r.id).collect();
        let gone: Vec<Removed> = self
            .ids
            .iter()
            .filter(|(id, _)| !there.contains(*id) && !known.contains(id))
            .map(|(id, at)| Removed {
                id: id.clone(),
                at: at.unwrap_or(now),
            })
            .collect();
        removed.extend(gone);
        limit(&mut removed);
        data.removed = removed;
        before
    }
}

/// The marks of a vault, in the order of its items and vaults.
pub(super) struct Marks {
    items: Vec<i64>,
    vaults: Vec<i64>,
    removed: Vec<Removed>,
}

impl Marks {
    /// Put them back in the vault they were taken from, which has the same items and vaults still.
    pub(super) fn restore(self, data: &mut VaultData) {
        data.items.iter_mut().zip(self.items).for_each(|(i, t)| i.touched = t);
        data.vaults.iter_mut().zip(self.vaults).for_each(|(v, t)| v.touched = t);
        data.removed = self.removed;
    }
}

/// The identifiers of what an item holds that can be deleted alone.
fn parts(i: &Item) -> impl Iterator<Item = &String> {
    let passkeys = i.passkeys.iter().map(|p| &p.id);
    passkeys.chain(i.attachments.iter().map(|a| &a.id))
}

/// The identifiers of all there is.
pub(super) fn ids(data: &VaultData) -> HashSet<String> {
    let items = data.items.iter().flat_map(|i| parts(i).chain([&i.id]));
    items.chain(data.vaults.iter().map(|v| &v.id)).cloned().collect()
}

/// In one order whatever the two copies did first, without the oldest beyond the limit.
pub(super) fn limit(removed: &mut Vec<Removed>) {
    removed.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    let extra = removed.len().saturating_sub(KEEP);
    removed.drain(..extra);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{Category, Passkey};

    #[test]
    fn a_save_marks_what_changed_and_what_is_gone_and_nothing_else() {
        let mut data = VaultData::new("a");
        let vault = data.add_vault("Work");
        for title in ["same", "starred", "deleted"] {
            let mut i = Item::new(Category::Login, &vault);
            i.title = title.into();
            i.updated = 5;
            data.items.push(i);
        }
        let p = Passkey {
            id: "key".into(),
            rp_id: "example.com".into(),
            user_handle: "anna".into(),
            user_name: String::new(),
            display_name: String::new(),
            private_key: String::new(),
            created: 0,
            replaced: false,
        };
        data.items[0].passkeys.push(p.clone());
        let saved = Saved::of(&data);
        saved.mark(&mut data, 10);
        assert!(data.items.iter().all(|i| i.touched == 0) && data.removed.is_empty());

        data.items[1].favorite = true;
        let gone = data.items.pop().unwrap();
        data.items[0].passkeys.clear();
        data.vaults[1].name = "Office".into();
        saved.mark(&mut data, 10);
        let touched: Vec<_> = data.items.iter().map(|i| i.touched).collect();
        assert_eq!(
            (touched, data.vaults[0].touched, data.vaults[1].touched),
            (vec![10, 10], 0, 10)
        );
        let mut ids: Vec<_> = data.removed.iter().map(|r| (r.id.as_str(), r.at)).collect();
        ids.sort_unstable();
        let mut expected = vec![(gone.id.as_str(), 10), ("key", 10)];
        expected.sort_unstable();
        assert_eq!(ids, expected);
        assert_eq!(data.items[1].updated, 5, "the date shown is that of the last edit");

        // put back, as when a passkey is imported again
        let saved = Saved::of(&data);
        data.items[0].passkeys.push(p);
        saved.mark(&mut data, 20);
        assert_eq!((data.removed.len(), data.items[0].touched), (1, 20));
    }

    #[test]
    fn what_leaves_the_trash_was_deleted_when_it_was_put_there() {
        let mut data = VaultData::new("a");
        let mut i = Item::new(Category::SecureNote, &data.vaults[0].id);
        i.trashed_at = Some(7);
        (i.updated, i.touched) = (3, 8);
        data.items.push(i);
        let saved = Saved::of(&data);
        data.items.clear();
        saved.mark(&mut data, 100);
        assert_eq!(data.removed[0].at, 8);
    }
}
