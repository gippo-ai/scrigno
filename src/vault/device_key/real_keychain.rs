//! Opt-in macOS test. Only this test thread can activate native storage.
//! All entries use a process-unique service. No credential values go into diagnostics.
use super::*;
use crate::vault::{Session, revision, storage};
use std::cell::Cell;

thread_local! {
    pub(super) static ACTIVE: Cell<bool> = const { Cell::new(false) };
}

struct Cleanup {
    entries: Vec<Entry>,
    dir: std::path::PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        ACTIVE.set(false);
        for entry in &self.entries {
            let _ = entry.delete_credential();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn absent(entry: &Entry) -> bool {
    matches!(
        entry.get_password().map(Zeroizing::new),
        Err(keyring_core::Error::NoEntry)
    )
}

#[test]
#[ignore = "uses isolated credentials in the real macOS login keychain"]
fn real_keychain_roundtrip() {
    let dir = std::env::temp_dir().join(crate::vault::new_id());
    std::fs::create_dir(&dir).unwrap();
    let mut cleanup = Cleanup { entries: vec![], dir };
    let dir = &cleanup.dir;
    let password = Zeroizing::new(crate::vault::new_id());
    let mut session = Session::prepare_in(dir, "test-only", &password, false).unwrap();
    let first = session.secret_key.clone();
    let normalized = Zeroizing::new(crypto::normalize_secret_key(&first).unwrap());
    let id = &normalized[2..8];
    ACTIVE.set(true);
    let store = system_store().unwrap();
    for kind in ["secret-key", "revision"] {
        let e = entry_for(store, kind, id).unwrap();
        assert!(absent(&e), "test entry must be absent before first write");
        cleanup.entries.push(e);
    }
    eprintln!("Isolated service: {}", service());
    assert!(!has_entry(store, id));
    session.finish_create(true).unwrap();
    assert!(has_entry(store, id));
    let other = if id == "AAAAAA" { "BBBBBB" } else { "AAAAAA" };
    assert!(!has_entry(store, other));
    assert!(!device_key_path_in(dir).exists());
    // Reopen with an independently constructed handle and no cached session.
    drop(session);
    let second_store = native_store().unwrap();
    let (key, loc) = recall_with(Some(&second_store), dir, Some(id)).unwrap();
    assert!(loc == Location::Keystore && key == normalized);
    assert!(Session::unlock_in(dir, "wrong", &key, true).is_err());
    let mut reopened = Session::unlock_in(dir, &password, &key, true).unwrap();
    let previous = std::fs::read_to_string(storage::vault_path_in(dir)).unwrap();
    let next = reopened
        .rotate_secret_key(&password, reopened.prepare_rotation())
        .unwrap();
    let (cached, loc) = recall_with(Some(&second_store), dir, Some(id)).unwrap();
    assert!(loc == Location::Keystore && cached != key);
    assert!(crypto::format_secret_key(&cached) == *next);
    assert!(Session::unlock_in(dir, &password, &key, false).is_err());
    assert!(!forget_with(Some(store), dir, id, &first));
    assert!(recall_with(Some(&second_store), dir, Some(id)).unwrap().0 == cached);
    let mut current = Session::unlock_in(dir, &password, &cached, false).unwrap();
    current.save().unwrap();
    std::fs::remove_file(storage::revision_path_in(dir)).unwrap();
    assert_eq!(revision::seen(dir, id), current.data.revision);
    storage::write_private(&storage::vault_path_in(dir), &previous).unwrap();
    let older = Session::unlock_in(dir, &password, &key, true).unwrap();
    assert!(older.rollback.is_some());
    assert!(recall_with(Some(&second_store), dir, Some(id)).unwrap().0 == cached);
    assert!(!older.forget_device_key());
    assert!(current.forget_device_key());
    assert!(!has_entry(store, id));
    assert!(absent(&cleanup.entries[0]));
    // Reproduce a legacy cache with the synthetic secret only.
    storage::write_private(&device_key_path_in(dir), &first).unwrap();
    ensure_remembered_with(Some(store), dir, id, &first);
    assert!(!device_key_path_in(dir).exists());
    assert!(recall_with(Some(&second_store), dir, Some(id)).unwrap().0 == key);
    assert!(forget_with(Some(store), dir, id, &first));
    cleanup.entries[1].delete_credential().unwrap();
    assert!(
        cleanup.entries.iter().all(absent),
        "Keychain must confirm both deletions"
    );
}
