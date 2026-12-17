//! Backups against a real vault in a throwaway directory, including the cases that could lose or leak files.

use super::*;
use crate::vault::{Category, Item, Session};
use proptest::prelude::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("scrigno-backup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A vault in `data` with one item, and its Secret Key.
fn vault(data: &Path, title: &str) -> (Session, String) {
    let mut s = Session::create_in(data, "a@example.com", "una password lunga").unwrap();
    let v = s.data.vaults[0].id.clone();
    let mut i = Item::new(Category::Login, &v);
    i.title = title.into();
    i.password = "segreto".into();
    s.data.items.push(i);
    s.save().unwrap();
    let key = s.secret_key.to_string();
    (s, key)
}

#[test]
fn names_round_trip_and_nothing_else_is_a_backup() {
    assert_eq!(parse_name(&file_name(1_700_000_000, 42)), Some((1_700_000_000, 42)));
    for not in [
        "vault.scrigno",
        "scrigno-backup-.scrigno",
        "scrigno-backup-12-r.scrigno",
        "scrigno-backup-12.scrigno",
        "scrigno-backup-12-r3.scrigno.bak",
        "scrigno-backup-x-r3.scrigno",
        "scrigno-backup--1-r3.scrigno",
        "notes.txt",
        "",
    ] {
        assert_eq!(parse_name(not), None, "{not:?}");
    }
}

#[test]
fn a_backup_is_a_verified_private_copy_and_opens_like_the_original() {
    let (data, folder) = (dir("write-data"), dir("write-folder"));
    let (s, key) = vault(&data, "GitHub");
    let path = write(&data, &folder, 1000, s.data.revision).unwrap();
    assert_eq!(
        path,
        folder.join(format!("scrigno-backup-1000-r{}.scrigno", s.data.revision))
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        std::fs::read(data.join("vault.scrigno")).unwrap()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // the copy opens with the same password and Secret Key, in a directory of its own
    let elsewhere = dir("write-elsewhere");
    std::fs::copy(&path, elsewhere.join("vault.scrigno")).unwrap();
    let opened = Session::unlock_in(&elsewhere, "una password lunga", &key, false).unwrap();
    assert_eq!(opened.data.items[0].title, "GitHub");
    // and a backup says what it is without being opened
    assert_eq!(inspect(&path).unwrap().account_name, "a@example.com");
}

#[test]
fn listing_pruning_and_deleting_touch_only_backups() {
    let (data, folder) = (dir("prune-data"), dir("prune-folder"));
    vault(&data, "x");
    for t in [100, 300, 200, 500, 400] {
        write(&data, &folder, t, t as u64).unwrap();
    }
    // other files that happen to live in the folder, including look-alikes
    let foreign = [
        "notes.txt",
        "scrigno-backup-1-r1.scrigno.old",
        "vault.scrigno",
        "scrigno-backup-x.scrigno",
    ];
    for f in foreign {
        std::fs::write(folder.join(f), "mine").unwrap();
    }
    std::fs::create_dir(folder.join("scrigno-backup-9-r9.scrigno")).unwrap();

    let times: Vec<i64> = list(&folder).iter().map(|b| b.time).collect();
    assert_eq!(
        times,
        vec![500, 400, 300, 200, 100],
        "newest first, and only real backups"
    );
    assert_eq!(prune(&folder, 3), 2);
    assert_eq!(
        list(&folder).iter().map(|b| b.time).collect::<Vec<_>>(),
        vec![500, 400, 300]
    );
    assert_eq!(prune(&folder, 0), 2, "at least one is always kept");
    assert_eq!(list(&folder).len(), 1);
    assert_eq!(delete_all(&folder), 1);
    for f in foreign {
        assert_eq!(
            std::fs::read_to_string(folder.join(f)).unwrap(),
            "mine",
            "{f} must be left alone"
        );
    }
    assert!(
        folder.join("scrigno-backup-9-r9.scrigno").is_dir(),
        "a directory with a backup's name is not touched"
    );
    assert!(list(Path::new("/no/such/folder")).is_empty());
}

#[test]
fn a_garbled_or_foreign_file_is_not_backed_up_and_not_restored() {
    let (data, folder) = (dir("bad-data"), dir("bad-folder"));
    vault(&data, "x");
    for bad in ["", "not json", "{}", r#"{"format":2}"#, "\u{0}\u{1}\u{2}"] {
        std::fs::write(data.join("vault.scrigno"), bad).unwrap();
        assert!(write(&data, &folder, 1, 1).is_err(), "{bad:?}");
        assert!(list(&folder).is_empty(), "nothing is left behind");
    }
    let junk = folder.join("junk.scrigno");
    std::fs::write(&junk, "hello").unwrap();
    assert!(restore(&dir("bad-target"), &junk).is_err());
    assert!(restore(&dir("bad-target2"), &folder.join("missing")).is_err());
    assert!(
        restore(&dir("bad-target3"), &folder).is_err(),
        "a directory is not a backup"
    );
}

#[test]
fn restoring_on_a_new_machine_brings_the_vault_back() {
    let (data, folder) = (dir("new-data"), dir("new-folder"));
    let (s, key) = vault(&data, "GitHub");
    let backup = write(&data, &folder, 1, s.data.revision).unwrap();
    drop(s);

    let fresh = dir("new-machine");
    let done = restore(&fresh, &backup).unwrap();
    assert_eq!(done.header.account_name, "a@example.com");
    assert_eq!(done.kept_previous, None);
    let opened = Session::unlock_in(&fresh, "una password lunga", &key, false).unwrap();
    assert_eq!(opened.data.items[0].title, "GitHub");
}

#[test]
fn restoring_over_a_vault_keeps_the_current_one_and_a_foreign_account_is_refused() {
    let (data, folder) = (dir("over-data"), dir("over-folder"));
    let (mut s, key) = vault(&data, "versione uno");
    let old = write(&data, &folder, 1, s.data.revision).unwrap();
    s.data.items[0].title = "versione due".into();
    s.save().unwrap();
    drop(s);
    let current = std::fs::read_to_string(data.join("vault.scrigno")).unwrap();

    let done = restore(&data, &old).unwrap();
    let kept = done.kept_previous.expect("the replaced vault is kept");
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), current);
    // the restored vault is the old one, and this device notices it is older than what it has seen
    let opened = Session::unlock_in(&data, "una password lunga", &key, false).unwrap();
    assert_eq!(opened.data.items[0].title, "versione uno");
    assert!(
        opened.rollback.is_some(),
        "an older vault is flagged, as for any older file"
    );

    // a backup of another account is refused, and nothing changes
    let other_data = dir("over-other");
    let other = Session::create_in(&other_data, "altro@example.com", "un'altra password").unwrap();
    let foreign = write(&other_data, &folder, 5, other.data.revision).unwrap();
    let before = std::fs::read_to_string(data.join("vault.scrigno")).unwrap();
    let err = restore(&data, &foreign).unwrap_err();
    assert!(err.contains("another account"), "{err}");
    assert_eq!(std::fs::read_to_string(data.join("vault.scrigno")).unwrap(), before);
}

#[test]
fn a_backup_still_opens_with_the_password_it_was_made_under() {
    // documented limit: changing the password does not reach copies made earlier
    let (data, folder) = (dir("old-data"), dir("old-folder"));
    let (mut s, key) = vault(&data, "x");
    let backup = write(&data, &folder, 1, s.data.revision).unwrap();
    s.change_password("una password nuova e lunga").unwrap();
    drop(s);
    let elsewhere = dir("old-elsewhere");
    std::fs::copy(&backup, elsewhere.join("vault.scrigno")).unwrap();
    assert!(Session::unlock_in(&elsewhere, "una password lunga", &key, false).is_ok());
    assert!(Session::unlock_in(&data, "una password lunga", &key, false).is_err());
}

#[test]
fn a_backup_is_due_only_for_a_change_with_a_place_to_put_it() {
    use std::time::Duration;
    let half_hour = Duration::from_secs(1800);
    let due = |enabled, folder: &str, last, rev, since: Option<u64>, force| {
        super::due(
            enabled,
            folder,
            last,
            rev,
            since.map(Duration::from_secs),
            half_hour,
            force,
        )
    };
    assert!(
        due(true, "/b", None, 5, None, false),
        "the first one, as soon as backups are on"
    );
    assert!(!due(false, "/b", None, 5, None, true), "off means off, even at lock");
    assert!(
        !due(true, "", None, 5, None, true) && !due(true, "  ", None, 5, None, true),
        "no folder"
    );
    assert!(
        !due(true, "/b", Some(5), 5, Some(99_999), true),
        "nothing changed since the last one"
    );
    assert!(!due(true, "/b", Some(4), 5, Some(60), false), "changed, but too soon");
    assert!(
        due(true, "/b", Some(4), 5, Some(60), true),
        "changed, too soon, but the session is ending"
    );
    assert!(
        due(true, "/b", Some(4), 5, Some(1800), false),
        "changed and the interval is over"
    );
}

proptest! {
    #[test]
    fn inspecting_arbitrary_text_never_panics(text in any::<String>()) {
        let _ = inspect_text(&text);
    }

    #[test]
    fn parsing_arbitrary_names_never_panics(name in any::<String>()) {
        let _ = parse_name(&name);
    }
}

#[test]
fn a_second_restore_cannot_overwrite_what_the_first_one_kept() {
    let (data, folder) = (dir("twice-data"), dir("twice-folder"));
    let (s, _) = vault(&data, "il vero archivio");
    let genuine = std::fs::read_to_string(data.join("vault.scrigno")).unwrap();
    let first = write(&data, &folder, 1, s.data.revision).unwrap();
    // a second backup with the same account id (planted, or just an older copy)
    let planted = folder.join("scrigno-backup-2-r1.scrigno");
    std::fs::copy(&first, &planted).unwrap();
    drop(s);

    // two restores in a row, even within the same second
    let one = restore(&data, &first).unwrap().kept_previous.unwrap();
    let two = restore(&data, &planted).unwrap().kept_previous.unwrap();
    assert_ne!(one, two, "each restore keeps its own copy");
    // the genuine vault is still among what was kept
    assert_eq!(std::fs::read_to_string(&one).unwrap(), genuine);
    assert!(
        one.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("vault.scrigno.before-restore-")
    );
}

#[test]
fn a_damaged_current_vault_is_replaced_and_kept_as_it_was() {
    let (data, folder) = (dir("damaged-data"), dir("damaged-folder"));
    let (s, key) = vault(&data, "da salvare");
    let good = write(&data, &folder, 1, s.data.revision).unwrap();
    drop(s);
    // the live file is garbage, not even text
    let junk: Vec<u8> = (0..200u32).map(|i| (i * 7 % 256) as u8).collect();
    std::fs::write(data.join("vault.scrigno"), &junk).unwrap();

    let done = restore(&data, &good).expect("a restore must work exactly when the vault is damaged");
    assert_eq!(
        std::fs::read(done.kept_previous.unwrap()).unwrap(),
        junk,
        "kept byte for byte"
    );
    assert!(Session::unlock_in(&data, "una password lunga", &key, false).is_ok());
}

fn restore(data_dir: &Path, backup: &Path) -> Result<Restored, String> {
    restore_checked(data_dir, backup, &inspect(backup)?)
}

#[test]
fn replacing_a_previewed_backup_is_refused_before_any_write() {
    let (data, folder) = (dir("swap-data"), dir("swap-folder"));
    let (mut s, _) = vault(&data, "original");
    let file = write(&data, &folder, 1, s.data.revision).unwrap();
    let preview = inspect(&file).unwrap();
    s.save().unwrap();
    std::fs::copy(vault_path_in(&data), &file).unwrap();
    let target = dir("swap-target");
    assert!(restore_checked(&target, &file, &preview).is_err());
    assert_eq!(std::fs::read_dir(target).unwrap().count(), 0);
}
