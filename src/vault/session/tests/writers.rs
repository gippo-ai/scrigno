//! Who may write the vault file, and what changing the password or key does to the keys: a stale session, a second
//! writer, a new account over an old vault, and the master password rule.

use super::*;

#[test]
fn changing_the_password_also_replaces_the_vault_key() {
    let dir = test_dir("change-vault-key");
    let mut s = Session::create_in(&dir, "a@example.com", "prima password lunga").unwrap();
    let key = s.secret_key.clone();
    let old_file = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    s.change_password("seconda password lunga").unwrap();
    with_login(&mut s, "dopo il cambio", "segreto-nuovo");
    s.save().unwrap();

    // someone who kept the old file, and knows the old password and the Secret Key, gets the old vault key out of it...
    let old: Envelope = serde_json::from_str(&old_file).unwrap();
    let norm = crypto::normalize_secret_key(&key).unwrap();
    let unlock = crypto::derive_unlock_key("prima password lunga", &norm, &old.account_name, &old.kdf).unwrap();
    let old_vault_key =
        crypto::open_aad(&unlock, &old.keyset, &old.aad("keyset")).expect("the old copy opens, as it must");
    let old_vault_key: [u8; 32] = old_vault_key.as_slice().try_into().unwrap();
    // ...and it must be useless against what was saved since
    let now: Envelope = serde_json::from_str(&std::fs::read_to_string(vault_path_in(&dir)).unwrap()).unwrap();
    assert!(
        crypto::open_aad(&old_vault_key, &now.data, &now.aad("data")).is_none(),
        "the old vault key still opens the current contents"
    );
    // while the new password opens it
    drop(s);
    let reopened = Session::unlock_in(&dir, "seconda password lunga", &key, false).unwrap();
    assert_eq!(reopened.data.items[0].title, "dopo il cambio");
}

#[test]
fn new_password_minimum_does_not_lock_out_old_vaults() {
    let old = test_dir("pre-policy");
    let sk = write_legacy_vault(&old, "test", "0123456789");
    Session::unlock_in(&old, "0123456789", &sk, false).unwrap();
    Session::unlock_in(&old, "0123456789", &sk, false).unwrap();
    let dir = test_dir("password-rule");
    assert!(Session::create_in(&dir, "test", "0123456789").is_err());
    assert!(
        Session::create_in(&dir, "a@example.com", "          ").is_err(),
        "ten spaces are the empty password"
    );
    assert!(Session::create_in(&dir, "a@example.com", "abc       ").is_err());
    assert!(!vault_path_in(&dir).exists(), "nothing was created");
    let mut s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    assert!(s.change_password("abc       ").is_err());
    assert!(s.verify_password("una password lunga"), "and the password is unchanged");
}

#[test]
fn a_session_that_is_behind_the_file_on_disk_cannot_overwrite_it() {
    let dir = test_dir("two-writers");
    let mut a = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let key = a.secret_key.clone();
    // a second process (or a second device that synced the file) opens the same vault
    let mut b = Session::unlock_in(&dir, "una password lunga", &key, false).unwrap();

    with_login(&mut a, "scritto da A", "uno");
    a.save().unwrap();
    with_login(&mut b, "scritto da B", "due");
    let err = b.save().unwrap_err().to_string();
    assert!(err.contains("changed by another"), "{err}");
    assert_eq!(
        b.data.revision,
        a.data.revision - 1,
        "B's counter did not advance for a save that did not happen"
    );

    // A's data is intact, and the high-water mark is still A's
    drop((a, b));
    let reopened = Session::unlock_in(&dir, "una password lunga", &key, false).unwrap();
    assert_eq!(reopened.data.items.len(), 1);
    assert_eq!(reopened.data.items[0].title, "scritto da A");
    assert!(reopened.rollback.is_none());
}

#[test]
fn a_synced_copy_with_the_same_revision_is_not_overwritten() {
    let dir = test_dir("two-writers-same-revision");
    let mut a = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let key = a.secret_key.clone();
    let mut b = Session::unlock_in(&dir, "una password lunga", &key, false).unwrap();
    let initial = std::fs::read(vault_path_in(&dir)).unwrap();
    // both devices save once from the same starting point: the same revision, different contents
    with_login(&mut a, "scritto da A", "uno");
    a.save().unwrap();
    let from_a = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    std::fs::write(vault_path_in(&dir), initial).unwrap();
    with_login(&mut b, "scritto da B", "due");
    b.save().unwrap();
    // the sync service now puts B's file where A's was
    assert_ne!(std::fs::read_to_string(vault_path_in(&dir)).unwrap(), from_a);
    with_login(&mut a, "ancora A", "tre");
    let err = a.save().unwrap_err().to_string();
    assert!(err.contains("changed by another"), "{err}");
    drop((a, b));
    let reopened = Session::unlock_in(&dir, "una password lunga", &key, false).unwrap();
    assert_eq!(reopened.data.items[0].title, "scritto da B", "B's save survives");
}

#[test]
fn changing_the_password_or_key_from_a_stale_session_is_refused_too() {
    let dir = test_dir("two-writers-keys");
    let mut a = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let key = a.secret_key.clone();
    let mut b = Session::unlock_in(&dir, "una password lunga", &key, false).unwrap();
    with_login(&mut a, "A", "x");
    a.save().unwrap();
    assert!(b.change_password("una password nuova").is_err());
    assert!(b.rotate_secret_key("una password lunga", b.prepare_rotation()).is_err());
    assert!(b.verify_password("una password lunga"), "B is untouched");
}

#[test]
fn creating_an_account_over_a_vault_keeps_the_vault_that_was_there() {
    let dir = test_dir("create-over");
    let first = Session::create_in(&dir, "prima@example.com", "una password lunga").unwrap();
    let before = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    drop(first);
    Session::create_in(&dir, "seconda@example.com", "un'altra password").unwrap();
    let kept: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("vault.scrigno.before-create-")
        })
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), before);
}

#[test]
fn an_older_authentic_file_or_a_missing_one_stops_writes_and_stale_approval() {
    let dir = test_dir("older-while-open");
    let file = vault_path_in(&dir);
    let mut a = Session::create_in(&dir, "test", "una password lunga").unwrap();
    let older = std::fs::read(&file).unwrap();
    a.save().unwrap();
    let newer = std::fs::read(&file).unwrap();
    std::fs::write(&file, &older).unwrap();
    assert!(a.save().is_err());
    assert_eq!(std::fs::read(&file).unwrap(), older);
    let mut b = Session::unlock_in(&dir, "una password lunga", &a.secret_key, false).unwrap();
    assert!(b.rollback.is_some());
    std::fs::write(&file, &newer).unwrap();
    assert!(b.accept_rollback(true).is_err());
    assert!(b.rollback.is_some());
    std::fs::remove_file(&file).unwrap();
    assert!(a.save().is_err());
    assert!(!file.exists());
}

#[test]
fn revision_overflow_does_not_wrap_or_write() {
    let dir = test_dir("revision-overflow");
    let mut a = Session::create_in(&dir, "test", "una password lunga").unwrap();
    let before = std::fs::read(vault_path_in(&dir)).unwrap();
    a.data.revision = u64::MAX;
    assert!(a.save().is_err());
    assert_eq!(a.data.revision, u64::MAX);
    assert_eq!(std::fs::read(vault_path_in(&dir)).unwrap(), before);
}
