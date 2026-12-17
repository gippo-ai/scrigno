//! The newest revision of the vault this device has seen, to notice a file that was swapped for an older one.
//!
//! The vault counts its saves inside the sealed contents, so the counter cannot be forged. This device keeps
//! the highest value it has opened (in a small file and in the system keystore when available). A vault
//! that opens with a lower revision was replaced by an older copy: restored from a backup, rolled back by a
//! sync service, or deliberately swapped to bring back deleted logins or old passwords.
//!
//! Limits: with no keystore the counter file sits next to the vault, so someone who can rewrite one can
//! rewrite the other. The check then only catches accidents and sync mishaps, not a careful attacker. And a
//! vault copied from another device legitimately looks older; the person decides in that case.

use super::device_key::{Store, entry_for, system_store};
use super::storage::{revision_path_in, write_private};
use std::path::Path;

const KIND: &str = "revision";

fn parse(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// The highest revision this device has recorded for the account (0 when none).
fn seen_with(store: Option<&Store>, dir: &Path, account_id: &str) -> u64 {
    let from_store = store
        .and_then(|s| entry_for(s, KIND, account_id))
        .and_then(|e| e.get_password().ok())
        .and_then(|v| parse(&v));
    // the file is one per data directory but the counter is one per account: it says whose it is
    let from_file = super::storage::read_small(&revision_path_in(dir), 128)
        .ok()
        .and_then(|v| {
            let (id, revision) = v.trim().split_once(':')?;
            (id == account_id).then(|| parse(revision)).flatten()
        });
    from_store.into_iter().chain(from_file).max().unwrap_or(0)
}

/// Write `revision` to the keystore (when it takes it) and to the file beside the vault. Both: a keystore that is
/// denied or down must not leave the device with no memory of what it has seen.
fn store_with(store: Option<&Store>, dir: &Path, account_id: &str, revision: u64) {
    let text = revision.to_string();
    if let Some(store) = store
        && let Some(e) = entry_for(store, KIND, account_id)
    {
        let _ = e.set_password(&text);
    }
    let _ = write_private(&revision_path_in(dir), &format!("{account_id}:{text}"));
}

/// Note that the vault has reached `revision`. The counter only ever goes up here: a stale writer, a second process or an
/// unreachable keystore must not be able to lower it. Lowering is an explicit act, `lower_with`.
fn record_with(store: Option<&Store>, dir: &Path, account_id: &str, revision: u64) {
    if revision > seen_with(store, dir, account_id) {
        store_with(store, dir, account_id, revision);
    }
}

/// The person accepted an older vault: make `revision` the counter, replacing a higher value everywhere it is kept.
fn lower_with(store: Option<&Store>, dir: &Path, account_id: &str, revision: u64) {
    if let Some(store) = store
        && let Some(e) = entry_for(store, KIND, account_id)
        && !(e.set_password(&revision.to_string()).is_ok()
            && e.get_password().ok().and_then(|v| parse(&v)) == Some(revision))
    {
        // could not overwrite it: remove the higher value rather than keep warning about a vault already accepted
        let _ = e.delete_credential();
    }
    let _ = write_private(&revision_path_in(dir), &format!("{account_id}:{revision}"));
}

pub(super) fn seen(dir: &Path, account_id: &str) -> u64 {
    seen_with(system_store(), dir, account_id)
}

pub(super) fn record(dir: &Path, account_id: &str, revision: u64) {
    record_with(system_store(), dir, account_id, revision);
}

/// Make `revision` the counter even if it is lower than before (the person accepted an older vault).
pub(super) fn lower_to(dir: &Path, account_id: &str, revision: u64) {
    lower_with(system_store(), dir, account_id, revision);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mock() -> Store {
        keyring_core::mock::Store::new().unwrap()
    }

    fn dir(name: &str) -> PathBuf {
        let d = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/revision-tests")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn nothing_recorded_means_zero() {
        let store = mock();
        assert_eq!(seen_with(Some(&store), &dir("none"), "AAAAAA"), 0);
        assert_eq!(seen_with(None, &dir("none-file"), "AAAAAA"), 0);
    }

    #[test]
    fn the_keystore_and_a_file_both_hold_the_counter() {
        let (store, d) = (mock(), dir("keystore"));
        record_with(Some(&store), &d, "AAAAAA", 7);
        assert_eq!(seen_with(Some(&store), &d, "AAAAAA"), 7);
        assert!(
            revision_path_in(&d).exists(),
            "a keystore outage must leave the file to go on"
        );
        assert_eq!(seen_with(Some(&store), &d, "BBBBBB"), 0, "other accounts are separate");
        // so a keystore that stops answering does not make the device forget what it has seen
        assert_eq!(seen_with(None, &d, "AAAAAA"), 7);
    }

    #[test]
    fn the_counter_only_goes_up_unless_told_to_come_down() {
        let (store, d) = (mock(), dir("raise-only"));
        record_with(Some(&store), &d, "AAAAAA", 9);
        record_with(Some(&store), &d, "AAAAAA", 3); // a stale writer, a second process
        record_with(None, &d, "AAAAAA", 1); // and with no keystore at all
        assert_eq!(seen_with(Some(&store), &d, "AAAAAA"), 9);
        lower_with(Some(&store), &d, "AAAAAA", 3); // the person accepted an older vault
        assert_eq!(seen_with(Some(&store), &d, "AAAAAA"), 3);
    }

    #[test]
    fn without_a_keystore_a_file_holds_it() {
        let d = dir("file");
        record_with(None, &d, "AAAAAA", 3);
        assert_eq!(seen_with(None, &d, "AAAAAA"), 3);
        assert!(revision_path_in(&d).exists());
    }

    #[test]
    fn accepting_an_older_vault_lowers_the_counter_everywhere() {
        let (store, d) = (mock(), dir("lower"));
        std::fs::write(revision_path_in(&d), "AAAAAA:9").unwrap(); // a stale file from before a keystore existed
        record_with(Some(&store), &d, "AAAAAA", 12);
        assert_eq!(seen_with(Some(&store), &d, "AAAAAA"), 12);
        lower_with(Some(&store), &d, "AAAAAA", 4);
        assert_eq!(
            seen_with(Some(&store), &d, "AAAAAA"),
            4,
            "neither the keystore nor a file keeps 12 or 9"
        );
    }

    #[test]
    fn a_failing_keystore_falls_back_to_the_file() {
        let (store, d) = (mock(), dir("failing"));
        let e = entry_for(&store, KIND, "AAAAAA").unwrap();
        let cred: &keyring_core::mock::Cred = e.as_any().downcast_ref().unwrap();
        cred.set_error(keyring_core::Error::NoStorageAccess("denied".into()));
        record_with(Some(&store), &d, "AAAAAA", 5);
        assert_eq!(seen_with(Some(&store), &d, "AAAAAA"), 5);
        assert!(revision_path_in(&d).exists());
    }

    #[test]
    fn a_new_account_in_the_same_directory_is_not_judged_by_the_old_ones_counter() {
        let d = dir("new-account");
        record_with(None, &d, "OLDACC", 40);
        assert_eq!(seen_with(None, &d, "OLDACC"), 40);
        // the file is per directory; the counter is per account
        assert_eq!(
            seen_with(None, &d, "NEWACC"),
            0,
            "a fresh vault must not look like a rollback"
        );
        record_with(None, &d, "NEWACC", 1);
        assert_eq!(seen_with(None, &d, "NEWACC"), 1);
    }

    #[test]
    fn garbage_is_ignored() {
        let d = dir("garbage");
        std::fs::write(revision_path_in(&d), "not a number").unwrap();
        assert_eq!(seen_with(None, &d, "AAAAAA"), 0);
    }
}
