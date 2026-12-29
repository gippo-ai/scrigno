//! Merging two copies of a vault that went on separately: two computers and a folder that a service keeps in sync, or a copy
//! carried by hand. Nothing here touches the disk or the network.
//!
//! There is no record of the last common state, so the rule is on time, per item: the version changed last is kept whole.
//! What would be lost for good is saved from the other version: its password goes to the history, its passkeys and attached
//! files stay.
//! Something deleted in one copy goes from the other too, unless it was changed there afterwards. Whichever copy is merged
//! into the other, the items come out the same, so two computers that merge each other's file agree.
//!
//! The settings are those of the copy that is open: they belong to the computer as much as to the vault.

#[cfg(test)]
mod tests;

use super::changes::{Removed, ids, limit, state};
use super::{ACTIVITY_KEEP, ActivityEntry, Attachment, HISTORY, Item, VaultData, VaultInfo};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// What a merge does to the open vault, by the names of the items.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    /// Only in the other copy.
    pub added: Vec<String>,
    /// Different, and changed last in the other copy: its version is taken.
    pub replaced: Vec<String>,
    /// Different, and changed last here: this version stays.
    pub kept: Vec<String>,
    /// Deleted in the other copy.
    pub removed: Vec<String>,
    /// Vaults added, renamed or deleted.
    pub vaults: usize,
    /// Whether an item or a vault comes out different from what it is here, even if only by an old password.
    pub changes: bool,
}

/// What is compared to tell whether two versions differ: not the mark a save leaves, which is there after any change.
fn contents(i: &Item) -> [u8; 32] {
    let mut plain = i.clone();
    plain.touched = 0;
    state(&plain)
}

/// The same, without what a merge adds to a version: which of two is taken must not depend on an earlier merge.
fn core(i: &Item) -> [u8; 32] {
    let mut plain = i.clone();
    plain.touched = 0;
    plain.password_history.clear();
    plain.passkeys.clear();
    plain.attachments.clear();
    state(&plain)
}

/// The deletions of both copies, each at its latest.
struct Deleted<'a>(HashMap<&'a str, i64>);

impl Deleted<'_> {
    /// Whether it was deleted, and nothing changed it since.
    fn after(&self, id: &str, last_change: i64) -> bool {
        self.0.get(id).is_some_and(|at| *at >= last_change)
    }
}

/// Merge `theirs` into `ours`.
pub fn merge(ours: &VaultData, theirs: &VaultData) -> (VaultData, Merged) {
    let mut out = ours.clone();
    let mut report = Merged::default();
    let mut deleted = Deleted(HashMap::new());
    for r in ours.removed.iter().chain(&theirs.removed) {
        let at = deleted.0.entry(&r.id).or_insert(r.at);
        *at = r.at.max(*at);
    }

    // the accounts whose passkeys are not the same in both
    let mut accounts = HashSet::new();
    let mut differ = |a: &Item, b: Option<&Item>| {
        let other = b.map_or(&[][..], |b| &b.passkeys);
        if a.passkeys != other {
            accounts.extend(a.passkeys.iter().chain(other).map(super::Passkey::of_account));
        }
    };
    let other: HashMap<&str, &Item> = theirs.items.iter().map(|i| (i.id.as_str(), i)).collect();
    let here: HashSet<&str> = ours.items.iter().map(|i| i.id.as_str()).collect();
    out.items.clear();
    for mine in &ours.items {
        let their = other.get(mine.id.as_str()).copied();
        differ(mine, their);
        let Some(their) = their else {
            if deleted.after(&mine.id, mine.changed()) {
                report.removed.push(mine.title.clone());
            } else {
                out.items.push(mine.clone());
            }
            continue;
        };
        let (item, is_mine) = one_of(mine, their, &deleted);
        if contents(mine) != contents(their) {
            let list = if is_mine {
                &mut report.kept
            } else {
                &mut report.replaced
            };
            list.push(item.title.clone());
        }
        out.items.push(item);
    }
    for their in theirs.items.iter().filter(|i| !here.contains(i.id.as_str())) {
        differ(their, None);
        if !deleted.after(&their.id, their.changed()) {
            report.added.push(their.title.clone());
            out.items.push(their.clone());
        }
    }
    out.settle_passkeys(&accounts);

    let used: HashSet<&str> = out.items.iter().map(|i| i.vault.as_str()).collect();
    out.vaults = vaults(&ours.vaults, &theirs.vaults, |v| {
        // one that still holds something stays, whatever was done to it
        deleted.after(&v.id, v.touched) && !used.contains(v.id.as_str())
    });
    report.vaults = different(&ours.vaults, &out.vaults);
    let before: HashMap<&str, [u8; 32]> = ours.items.iter().map(|i| (i.id.as_str(), contents(i))).collect();
    report.changes = report.vaults > 0
        || out.items.len() != before.len()
        || out
            .items
            .iter()
            .any(|i| before.get(i.id.as_str()) != Some(&contents(i)));

    let there = ids(&out);
    out.removed = (deleted.0.into_iter())
        .filter(|(id, _)| !there.contains(*id))
        .map(|(id, at)| Removed { id: id.into(), at })
        .collect();
    limit(&mut out.removed);

    activity(&mut out.ssh_activity, &theirs.ssh_activity);
    activity(&mut out.cli_activity, &theirs.cli_activity);
    activity(&mut out.browser_activity, &theirs.browser_activity);
    if theirs.recovery.as_ref().map(|r| r.created) > ours.recovery.as_ref().map(|r| r.created) {
        out.recovery.clone_from(&theirs.recovery);
    }
    // the next save goes past both, so neither computer takes the result for an older vault
    out.revision = ours.revision.max(theirs.revision);
    (out, report)
}

/// The version changed last, with what must not be lost of the other, and whether it is `mine`.
fn one_of(mine: &Item, their: &Item, deleted: &Deleted) -> (Item, bool) {
    // the same moment: any rule does, as long as it does not depend on which copy is open
    let rank = |i: &Item| (i.changed(), core(i));
    let order = rank(mine).cmp(&rank(their));
    let is_mine = order.is_ge();
    let (last, other) = if is_mine { (mine, their) } else { (their, mine) };
    let mut item = last.clone();
    item.touched = mine.touched.max(their.touched);
    if contents(mine) == contents(their) {
        return (item, true);
    }
    // the same version, to which other merges added other things: neither is the last, so what comes out is in one order
    let same_version = order.is_eq();

    // what is already in the version taken keeps its order: only something added is put in its place
    let older = other
        .password_history
        .iter()
        .filter(|old| !last.password_history.contains(old));
    let mut history: Vec<_> = last.password_history.iter().chain(older).cloned().collect();
    let newest_first = |all: &mut Vec<(i64, String)>| {
        all.sort_by(|x, y| (Reverse(x.0), &x.1).cmp(&(Reverse(y.0), &y.1)));
    };
    if same_version || history.len() > last.password_history.len() {
        newest_first(&mut history);
        history.truncate(HISTORY);
    }
    let known = other.password.is_empty()
        || other.password == last.password
        || history.iter().any(|(_, password)| *password == other.password);
    if !known {
        // there is always room for the one that was in use until the other version was made
        history.truncate(HISTORY - 1);
        history.push((last.changed(), other.password.clone()));
        newest_first(&mut history);
    }
    item.password_history = history;

    // a passkey goes only if every version that has it is from before it was deleted
    let stays = |i: &Item, id: &str| i.passkeys.iter().any(|p| p.id == id) && !deleted.after(id, i.changed());
    let of_last: HashSet<&str> = last.passkeys.iter().map(|p| p.id.as_str()).collect();
    let more = other.passkeys.iter().filter(|p| !of_last.contains(p.id.as_str()));
    item.passkeys = (last.passkeys.iter().chain(more))
        .filter(|p| stays(last, &p.id) || stays(other, &p.id))
        .cloned()
        .collect();
    if same_version {
        let replaced: HashSet<&str> = other
            .passkeys
            .iter()
            .filter(|p| p.replaced)
            .map(|p| p.id.as_str())
            .collect();
        for p in &mut item.passkeys {
            p.replaced |= replaced.contains(p.id.as_str());
        }
    }
    if same_version || item.passkeys.iter().any(|p| !of_last.contains(p.id.as_str())) {
        item.passkeys
            .sort_by(|x, y| (x.created, &x.id).cmp(&(y.created, &y.id)));
    }
    item.attachments = attachments(last, other, same_version, deleted);
    (item, is_mine)
}

/// The files of both versions, each unless every version that has it is from before it was deleted, as for a passkey. A file is
/// never changed, so the same one is the same in both.
fn attachments(last: &Item, other: &Item, same_version: bool, deleted: &Deleted) -> Vec<Attachment> {
    let has = |i: &Item, id: &str| i.attachments.iter().any(|a| a.id == id);
    let stays = |i: &Item, id: &str| has(i, id) && !deleted.after(id, i.changed());
    let more = other.attachments.iter().filter(|a| !has(last, &a.id));
    let mut all: Vec<Attachment> = (last.attachments.iter().chain(more))
        .filter(|a| stays(last, &a.id) || stays(other, &a.id))
        .cloned()
        .collect();
    if same_version || all.iter().any(|a| !has(last, &a.id)) {
        all.sort_by(|x, y| (x.added, &x.id).cmp(&(y.added, &y.id)));
    }
    all
}

/// The vaults of both, each with the name it was given last, in the order they have here.
fn vaults(ours: &[VaultInfo], theirs: &[VaultInfo], gone: impl Fn(&VaultInfo) -> bool) -> Vec<VaultInfo> {
    let mut all: Vec<VaultInfo> = ours.to_vec();
    for their in theirs {
        match all.iter_mut().find(|v| v.id == their.id) {
            Some(v) if (their.touched, &their.name) > (v.touched, &v.name) => *v = their.clone(),
            Some(_) => {}
            None => all.push(their.clone()),
        }
    }
    let left: Vec<VaultInfo> = all.iter().filter(|v| !gone(v)).cloned().collect();
    if left.is_empty() {
        // there is always one to put things in
        return all
            .into_iter()
            .max_by(|a, b| (a.touched, &a.id).cmp(&(b.touched, &b.id)))
            .into_iter()
            .collect();
    }
    left
}

/// How many vaults are only in one of the two, or have another name.
fn different(before: &[VaultInfo], after: &[VaultInfo]) -> usize {
    let same = |a: &VaultInfo, all: &[VaultInfo]| all.iter().any(|b| a.id == b.id && a.name == b.name);
    let changed = after.iter().filter(|v| !same(v, before)).count();
    changed + before.iter().filter(|v| after.iter().all(|a| a.id != v.id)).count()
}

/// The lines of both logs, oldest first.
fn activity(ours: &mut Vec<ActivityEntry>, theirs: &[ActivityEntry]) {
    let new: Vec<_> = theirs.iter().filter(|e| !ours.contains(e)).cloned().collect();
    if new.is_empty() {
        return;
    }
    ours.extend(new);
    ours.sort_by_key(|e| e.time);
    let extra = ours.len().saturating_sub(ACTIVITY_KEEP);
    ours.drain(..extra);
}
