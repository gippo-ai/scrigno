//! Session tests. Each test works in its own directory under target/, never through SCRIGNO_HOME,
//! so they can run in parallel with the others that set that process-global variable.

use super::*;
use crate::vault::storage::{legacy_backup_path_in, vault_path_in};
use crate::vault::{Category, Item};

pub(super) fn test_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/session-tests")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn with_login(s: &mut Session, title: &str, password: &str) {
    let v = s.data.vaults[0].id.clone();
    let mut i = Item::new(Category::Login, &v);
    i.title = title.into();
    i.password = password.into();
    s.data.items.push(i);
}

/// A format 1 file exactly as the previous release wrote it: PBKDF2, no associated data.
pub(super) fn write_legacy_vault(dir: &Path, account: &str, password: &str) -> String {
    let account_id = crypto::new_account_id();
    let secret = crypto::new_secret_key(&account_id);
    let norm = crypto::normalize_secret_key(&secret).unwrap();
    let kdf = KdfParams::legacy();
    let unlock = crypto::derive_unlock_key(password, &norm, account, &kdf).unwrap();
    let vault_key = crypto::random_key();
    let mut data = VaultData::new(account);
    let v = data.vaults[0].id.clone();
    let mut i = Item::new(Category::Login, &v);
    i.title = "vecchio".into();
    i.password = "pw-del-passato".into();
    data.items.push(i);
    let env = Envelope {
        format: 1,
        account_name: account.into(),
        account_id,
        kdf,
        keyset: crypto::seal(&unlock, &*vault_key),
        data: crypto::seal(&vault_key, &serde_json::to_vec(&data).unwrap()),
    };
    write_private(&vault_path_in(dir), &serde_json::to_string_pretty(&env).unwrap()).unwrap();
    secret
}

pub(super) fn read_envelope(dir: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(vault_path_in(dir)).unwrap()).unwrap()
}

#[test]
fn create_save_unlock() {
    let dir = test_dir("roundtrip");
    let mut s = Session::create_in(&dir, "prova@example.com", "una password lunga").unwrap();
    with_login(&mut s, "x", "segretissima");
    s.save().unwrap();
    let sk = s.secret_key.clone();
    drop(s);

    assert!(Session::unlock_in(&dir, "sbagliata", &sk, true).is_err());
    let s2 = Session::unlock_in(&dir, "una password lunga", &sk, true).unwrap();
    assert_eq!(s2.data.items.len(), 1);

    let text = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    let env = read_envelope(&dir);
    assert_eq!(env["format"], 2);
    assert_eq!(env["kdf"]["alg"], "argon2id");
    assert_eq!(env["kdf"]["memory_kib"], 65536);
    assert!(
        !text.contains("segretissima") && !text.contains("\"title\""),
        "contents must be sealed"
    );
}

#[test]
fn wrong_secret_key_or_account_is_refused() {
    let dir = test_dir("wrong-secret");
    let s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let other = crypto::new_secret_key(&crypto::new_account_id());
    assert!(Session::unlock_in(&dir, "una password lunga", &other, true).is_err());
    assert!(Session::unlock_in(&dir, "una password lunga", "A3-nonvalida", true).is_err());
    assert!(Session::unlock_in(&dir, "una password lunga", &s.secret_key, true).is_ok());
}

#[test]
fn legacy_file_is_upgraded_and_backed_up() {
    let dir = test_dir("upgrade");
    let secret = write_legacy_vault(&dir, "vecchio@example.com", "password di una volta");
    let original = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    assert_eq!(read_envelope(&dir)["format"], 1);

    let s = Session::unlock_in(&dir, "password di una volta", &secret, true).unwrap();
    assert_eq!(s.data.items.len(), 1);
    assert_eq!(s.data.items[0].password, "pw-del-passato");

    // the file on disk is now format 2 with Argon2id, and the old one is kept untouched
    let env = read_envelope(&dir);
    assert_eq!(env["format"], 2);
    assert_eq!(env["kdf"]["alg"], "argon2id");
    assert_eq!(std::fs::read_to_string(legacy_backup_path_in(&dir)).unwrap(), original);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(legacy_backup_path_in(&dir))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "the backup holds secrets too");
    }

    // and it opens again as format 2, with the same contents
    let again = Session::unlock_in(&dir, "password di una volta", &secret, true).unwrap();
    assert_eq!(again.data.items[0].title, "vecchio");
}

#[test]
fn an_older_legacy_vault_still_opens_and_asks_about_the_rollback() {
    let dir = test_dir("upgrade-after-rollback");
    let secret = write_legacy_vault(&dir, "vecchio@example.com", "password di una volta");
    let account_id = crypto::normalize_secret_key(&secret).unwrap()[2..8].to_string();
    // this device has already opened a newer copy of the vault
    crate::vault::revision::record(&dir, &account_id, 50);
    let s = Session::unlock_in(&dir, "password di una volta", &secret, false).expect("the old vault opens");
    assert!(s.rollback.is_some(), "and the person is asked about the older copy");
    assert_eq!(read_envelope(&dir)["format"], 2);
    // the upgrade did not move the revision, so locking without accepting does not make the warning go away
    let found = s.rollback.clone().unwrap().found;
    drop(s);
    let again = Session::unlock_in(&dir, "password di una volta", &secret, false).unwrap();
    assert_eq!(again.rollback.map(|r| r.found), Some(found));
}

#[test]
fn an_upgrade_never_overwrites_an_earlier_legacy_backup() {
    let dir = test_dir("upgrade-keeps-backup");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(legacy_backup_path_in(&dir), "copia precedente").unwrap();
    let secret = write_legacy_vault(&dir, "vecchio@example.com", "password di una volta");
    Session::unlock_in(&dir, "password di una volta", &secret, false).unwrap();
    assert_eq!(
        std::fs::read_to_string(legacy_backup_path_in(&dir)).unwrap(),
        "copia precedente"
    );
    let kept = std::fs::read_dir(&dir)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("vault.scrigno.v1.bak-")
        })
        .count();
    assert_eq!(kept, 1, "the new backup sits beside the old one");
}

#[test]
fn failed_upgrade_attempt_with_wrong_password_changes_nothing() {
    let dir = test_dir("upgrade-wrong-password");
    let secret = write_legacy_vault(&dir, "vecchio@example.com", "password di una volta");
    let before = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    assert!(Session::unlock_in(&dir, "sbagliata", &secret, true).is_err());
    assert_eq!(std::fs::read_to_string(vault_path_in(&dir)).unwrap(), before);
    assert!(!legacy_backup_path_in(&dir).exists());
}

#[test]
fn downgrade_and_inconsistent_headers_are_refused() {
    let dir = test_dir("downgrade");
    let s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let sk = s.secret_key.clone();
    let good = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    let edit = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut v: serde_json::Value = serde_json::from_str(&good).unwrap();
        f(&mut v);
        std::fs::write(vault_path_in(&dir), serde_json::to_string(&v).unwrap()).unwrap();
        Session::unlock_in(&dir, "una password lunga", &sk, true)
    };
    // claiming the weak legacy format over an Argon2id file
    assert!(edit(&|v| v["format"] = 1.into()).is_err());
    // claiming the legacy algorithm inside a format 2 file
    assert!(
        edit(&|v| {
            v["kdf"]["alg"] = "PBES2g-HS256".into();
            v["kdf"]["iterations"] = 650_000.into();
        })
        .is_err()
    );
    // a version from the future, and a nonsense one
    assert!(edit(&|v| v["format"] = 3.into()).is_err());
    assert!(edit(&|v| v["format"] = 0.into()).is_err());
    // a cost lowered to make guessing cheap
    assert!(edit(&|v| v["kdf"]["memory_kib"] = 1024.into()).is_err());
    assert!(edit(&|v| v["kdf"]["iterations"] = 1.into()).is_err());
    // the untouched file still opens
    std::fs::write(vault_path_in(&dir), &good).unwrap();
    assert!(Session::unlock_in(&dir, "una password lunga", &sk, true).is_ok());
}

#[test]
fn swapped_or_corrupted_parts_are_refused() {
    let dir = test_dir("tamper");
    let s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let sk = s.secret_key.clone();
    let good = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&good).unwrap();
    let (keyset, data) = (v["keyset"].clone(), v["data"].clone());
    v["keyset"] = data;
    v["data"] = keyset;
    std::fs::write(vault_path_in(&dir), serde_json::to_string(&v).unwrap()).unwrap();
    assert!(Session::unlock_in(&dir, "una password lunga", &sk, true).is_err());
}

#[test]
fn change_password_rewraps_under_a_fresh_salt() {
    let dir = test_dir("change-password");
    let mut s = Session::create_in(&dir, "a@example.com", "prima password lunga").unwrap();
    with_login(&mut s, "x", "y");
    s.save().unwrap();
    let sk = s.secret_key.clone();
    let salt_before = read_envelope(&dir)["kdf"]["salt"].clone();
    s.change_password("seconda password lunga").unwrap();
    assert_ne!(read_envelope(&dir)["kdf"]["salt"], salt_before);
    drop(s);
    assert!(Session::unlock_in(&dir, "prima password lunga", &sk, true).is_err());
    assert_eq!(
        Session::unlock_in(&dir, "seconda password lunga", &sk, true)
            .unwrap()
            .data
            .items
            .len(),
        1
    );
}

#[test]
fn the_device_remembers_the_secret_key_only_when_asked() {
    use crate::vault::storage::device_key_path_in;
    let dir = test_dir("remember");
    let s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let sk = s.secret_key.clone();
    // creating an account remembers the key (as a file here: tests never reach the real keystore)
    assert!(device_key_path_in(&dir).exists());

    // forgotten, and unlocked without asking to remember: nothing is written back
    std::fs::remove_file(device_key_path_in(&dir)).unwrap();
    Session::unlock_in(&dir, "una password lunga", &sk, false).unwrap();
    assert!(!device_key_path_in(&dir).exists());

    // asking to remember writes it again
    Session::unlock_in(&dir, "una password lunga", &sk, true).unwrap();
    assert!(device_key_path_in(&dir).exists());
}

#[test]
fn an_older_vault_file_is_flagged_as_a_rollback() {
    let dir = test_dir("rollback");
    let mut s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let sk = s.secret_key.clone();
    let old_file = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    let old_revision = s.data.revision;

    with_login(&mut s, "nuovo", "pw");
    s.save().unwrap();
    let new_revision = s.data.revision;
    assert!(new_revision > old_revision, "every save counts");
    drop(s);

    // a normal unlock is fine
    assert!(
        Session::unlock_in(&dir, "una password lunga", &sk, true)
            .unwrap()
            .rollback
            .is_none()
    );

    // the file is replaced by the older copy
    std::fs::write(vault_path_in(&dir), &old_file).unwrap();
    let mut s = Session::unlock_in(&dir, "una password lunga", &sk, true).unwrap();
    assert_eq!(
        s.rollback,
        Some(Rollback {
            seen: new_revision,
            found: old_revision
        })
    );
    assert!(s.data.items.is_empty(), "this really is the old content");

    // nothing may be written over it until the person decides
    assert!(s.save().is_err());
    assert_eq!(std::fs::read_to_string(vault_path_in(&dir)).unwrap(), old_file);

    // asking again before accepting still warns (the warning is not consumed by being seen)
    assert!(
        Session::unlock_in(&dir, "una password lunga", &sk, true)
            .unwrap()
            .rollback
            .is_some()
    );

    // accepting makes the old vault the current one
    s.accept_rollback();
    assert!(s.rollback.is_none());
    s.save().unwrap();
    drop(s);
    assert!(
        Session::unlock_in(&dir, "una password lunga", &sk, true)
            .unwrap()
            .rollback
            .is_none()
    );
}

#[test]
fn the_master_password_can_be_checked_without_touching_the_disk() {
    let dir = test_dir("verify");
    let s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    assert!(s.verify_password("una password lunga"));
    assert!(
        s.verify_password("  una password lunga  "),
        "same normalisation as unlocking"
    );
    assert!(!s.verify_password("un'altra"));
    std::fs::remove_file(vault_path_in(&dir)).unwrap();
    assert!(s.verify_password("una password lunga"), "needs no file");
}

/// A vault file that was damaged or edited on disk (a bad sync, a flipped bit, a truncated copy) is refused
/// cleanly, never opened wrongly and never a crash.
#[test]
fn damaged_files_are_refused_without_panicking() {
    use proptest::prelude::*;
    use proptest::test_runner::{Config, TestRunner};

    let dir = test_dir("damaged");
    let s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let sk = s.secret_key.clone();
    let good = std::fs::read(vault_path_in(&dir)).unwrap();

    // each case costs a key derivation, so few cases; the strategy mixes flips, cuts and appended junk
    let mut runner = TestRunner::new(Config::with_cases(40));
    let strategy = (
        0..good.len(),
        any::<u8>(),
        0..good.len(),
        prop::collection::vec(any::<u8>(), 0..8),
        0u8..3,
    );
    runner
        .run(&strategy, |(at, byte, cut, junk, mode)| {
            let mut bytes = good.clone();
            match mode {
                0 => bytes[at] = byte,
                1 => bytes.truncate(cut),
                _ => bytes.extend_from_slice(&junk),
            }
            std::fs::write(vault_path_in(&dir), &bytes).unwrap();
            match Session::unlock_in(&dir, "una password lunga", &sk, false) {
                Err(_) => {}
                // only an edit that leaves the JSON equivalent (a byte replaced by itself, trailing whitespace)
                // may still open, and then it must be the very same vault
                Ok(opened) => prop_assert_eq!(opened.data.account_name.as_str(), "a@example.com"),
            }
            Ok(())
        })
        .unwrap();
}

#[test]
fn rotating_the_secret_key_voids_the_old_key_and_old_shares() {
    use crate::recovery::share::{create, recover};
    let dir = test_dir("rotate");
    let mut s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    with_login(&mut s, "prima", "segreto");
    s.save().unwrap();
    let old_key = s.secret_key.clone();
    let old_shares = create(&old_key, 2, 3).unwrap();

    // the master password is required, and a wrong one changes nothing
    assert!(s.rotate_secret_key("sbagliata").is_err());
    assert_eq!(*s.secret_key, *old_key);
    assert!(Session::unlock_in(&dir, "una password lunga", &old_key, false).is_ok());

    let new_key = s.rotate_secret_key("una password lunga").unwrap();
    assert_ne!(*new_key, *old_key);
    // same account (the first block of the key stays), different secret part
    assert_eq!(
        &crypto::normalize_secret_key(&new_key).unwrap()[2..8],
        &crypto::normalize_secret_key(&old_key).unwrap()[2..8]
    );
    assert_eq!(*s.secret_key, *new_key);
    drop(s);

    // the old key, and the old shares put back together, no longer open it; the new key does, with the same data
    assert!(Session::unlock_in(&dir, "una password lunga", &old_key, false).is_err());
    let from_old_shares = recover(&old_shares.shares[..2]).unwrap();
    assert!(Session::unlock_in(&dir, "una password lunga", &from_old_shares, false).is_err());
    let reopened = Session::unlock_in(&dir, "una password lunga", &new_key, false).unwrap();
    assert_eq!(reopened.data.items.len(), 1);
    assert_eq!(reopened.data.items[0].password, "segreto");
    // the device remembers the new key (here as a file: tests never reach the keystore)
    let remembered = std::fs::read_to_string(dir.join("device-secret-key")).unwrap();
    assert_eq!(
        crypto::normalize_secret_key(&remembered),
        crypto::normalize_secret_key(&new_key)
    );
}

#[test]
fn a_lost_secret_key_is_recovered_from_shares_and_the_password_still_matters() {
    use crate::recovery::share::{create, recover};
    let dir = test_dir("recover");
    let s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let key = s.secret_key.clone();
    let set = create(&key, 3, 5).unwrap();
    drop(s);
    // the Emergency Kit and the device copy are gone
    let _ = std::fs::remove_file(dir.join("device-secret-key"));

    let recovered = recover(&[set.shares[4].clone(), set.shares[1].clone(), set.shares[2].clone()]).unwrap();
    assert!(Session::unlock_in(&dir, "una password lunga", &recovered, true).is_ok());
    // the shares alone are not enough: a wrong password still fails with the right key
    assert!(Session::unlock_in(&dir, "indovinata a caso", &recovered, false).is_err());
    // and two shares of three are not the key
    assert!(recover(&set.shares[..2]).is_err());
}

#[test]
fn a_failed_rotation_leaves_the_vault_as_it_was() {
    let dir = test_dir("rotate-fails");
    let mut s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    let key = s.secret_key.clone();
    s.data.recovery = Some(crate::vault::RecoveryInfo {
        set: "a1b2c3".into(),
        threshold: 2,
        total: 3,
        created: 1,
    });
    // make the file impossible to replace: a directory where the vault file goes
    std::fs::remove_file(vault_path_in(&dir)).unwrap();
    std::fs::create_dir(vault_path_in(&dir)).unwrap();
    assert!(s.rotate_secret_key("una password lunga").is_err());
    assert_eq!(*s.secret_key, *key, "the key in memory is still the old one");
    assert!(s.data.recovery.is_some(), "and so are the recorded shares");
    assert!(s.verify_password("una password lunga"));
}

#[test]
fn a_backup_is_made_only_from_a_file_that_still_authenticates() {
    use crate::vault::backup;
    let dir = test_dir("backup-source");
    let folder = test_dir("backup-target");
    let mut s = Session::create_in(&dir, "a@example.com", "una password lunga").unwrap();
    with_login(&mut s, "x", "y");
    s.save().unwrap();
    let path = s.backup_to(&folder).unwrap();
    assert!(path.starts_with(&folder));
    assert_eq!(backup::list(&folder).len(), 1);
    assert_eq!(backup::list(&folder)[0].revision, s.data.revision);

    // a file damaged on disk (a flipped byte in the sealed part) is not copied as if it were good
    let good = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&good).unwrap();
    let data = v["data"]["data"].as_str().unwrap().to_string();
    // change the first character of the sealed contents (base64, so always ASCII)
    let flipped = match data.strip_prefix('A') {
        Some(rest) => format!("B{rest}"),
        None => format!("A{}", &data[1..]),
    };
    v["data"]["data"] = flipped.into();
    std::fs::write(vault_path_in(&dir), serde_json::to_string(&v).unwrap()).unwrap();
    let before = backup::list(&folder).len();
    assert!(s.backup_to(&folder).unwrap_err().contains("verification"));
    assert_eq!(backup::list(&folder).len(), before, "nothing new was written");
    // and another account's file is not this vault
    assert!(!s.can_open("not json"));
}

mod writers;
