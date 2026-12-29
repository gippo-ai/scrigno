//! Which formats a file may declare, what is said of the others, and the one a vault with passkeys has.

use super::super::super::storage::{Envelope, written_by_newer_version_in};
use super::*;
use crate::vault::{Keep, NewLogin, Passkey, backup};

#[test]
fn a_vault_from_a_later_version_is_told_from_a_damaged_one() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/session-tests/newer");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(!written_by_newer_version_in(&dir), "no vault");
    // the layout of a later format is not known: only its number is read
    for (text, newer) in [
        (r#"{"format": 6}"#, true),
        (r#"{"format": 5}"#, false),
        (r#"{"format": 4294967296, "keyset": 7, "something": []}"#, true),
        (r#"{"format": 4}"#, false),
        (r#"{"format": 3}"#, false),
        (r#"{"format": 2}"#, false),
        (r#"{"format": 1, "account_name": "a"}"#, false),
        (r#"{"format": 0}"#, false),
        (r#"{"format": -3}"#, false),
        (r#"{"format": "4"}"#, false),
        ("[4]", false),
        ("damaged", false),
    ] {
        std::fs::write(dir.join("vault.scrigno"), text).unwrap();
        assert_eq!(written_by_newer_version_in(&dir), newer, "{text}");
        let why = Envelope::parse(text).err().expect("not a vault this version opens");
        assert_eq!(why.contains("newer version"), newer, "{text}: {why}");
    }
}

const PASSWORD: &str = "una password lunga";

fn passkey(id: &str, handle: &str) -> Passkey {
    Passkey {
        id: id.into(),
        rp_id: "example.com".into(),
        user_handle: handle.into(),
        user_name: "anna".into(),
        display_name: String::new(),
        private_key: "cHJpdmF0ZQ".into(),
        created: 0,
        replaced: false,
    }
}

fn new_login() -> Keep {
    Keep::New {
        title: "Example".into(),
        username: "anna".into(),
        url: "https://example.com".into(),
    }
}

fn declared(dir: &Path) -> u64 {
    read_envelope(dir)["format"].as_u64().unwrap()
}

/// Change the number the file declares and nothing else.
fn declare(dir: &Path, format: u32) {
    let mut env = read_envelope(dir);
    env["format"] = format.into();
    std::fs::write(vault_path_in(dir), env.to_string()).unwrap();
}

#[test]
fn only_a_vault_with_a_passkey_has_the_format_earlier_versions_refuse() {
    let dir = test_dir("passkey-format");
    let mut s = Session::create_in(&dir, "a", PASSWORD).unwrap();
    let sk = s.secret_key.clone();
    with_login(&mut s, "x", "pw");
    s.save().unwrap();
    assert_eq!(declared(&dir), 2);

    assert_eq!(s.add_passkey(new_login(), passkey("p", "u")).unwrap(), "Example");
    assert_eq!(declared(&dir), 3);
    drop(s);
    let mut s = Session::unlock_in(&dir, PASSWORD, &sk, false).unwrap();
    assert_eq!(s.data.items[1].passkeys, [passkey("p", "u")]);
    assert!(s.verify_password(PASSWORD));

    // in the trash it is still there to be lost
    s.data.items[1].trashed_at = Some(crate::time::now());
    s.save().unwrap();
    assert_eq!(declared(&dir), 3);
    s.data.items.remove(1);
    s.save().unwrap();
    assert_eq!(declared(&dir), 2);
    drop(s);
    assert!(Session::unlock_in(&dir, PASSWORD, &sk, false).is_ok());
}

#[test]
fn the_declared_format_cannot_be_changed_by_hand() {
    let dir = test_dir("passkey-declared");
    let mut s = Session::create_in(&dir, "a", PASSWORD).unwrap();
    let sk = s.secret_key.clone();
    declare(&dir, 3);
    assert!(Session::unlock_in(&dir, PASSWORD, &sk, false).is_err());
    declare(&dir, 2);
    assert!(Session::unlock_in(&dir, PASSWORD, &sk, false).is_ok());
    s.disk_hash = Some(file_hash(&std::fs::read_to_string(vault_path_in(&dir)).unwrap()));
    s.add_passkey(new_login(), passkey("p", "u")).unwrap();
    declare(&dir, 2);
    assert!(Session::unlock_in(&dir, PASSWORD, &sk, false).is_err());
}

#[test]
fn keys_change_and_backups_work_with_a_passkey_inside() {
    let dir = test_dir("passkey-keys");
    let mut s = Session::create_in(&dir, "a", PASSWORD).unwrap();
    s.add_passkey(new_login(), passkey("p", "u")).unwrap();
    let copy = s.backup_to(&dir.join("backups")).unwrap();
    assert!(s.can_open(&std::fs::read_to_string(&copy).unwrap()));
    assert_eq!(backup::inspect(&copy).unwrap().format, 3);

    s.change_password("un'altra password lunga").unwrap();
    let fresh = s.prepare_rotation();
    let sk = s.rotate_secret_key("un'altra password lunga", fresh).unwrap();
    drop(s);
    let s = Session::unlock_in(&dir, "un'altra password lunga", &sk, false).unwrap();
    assert_eq!(s.data.items[0].passkeys.len(), 1);
}

#[test]
fn a_passkey_that_cannot_be_saved_is_taken_back() {
    let dir = test_dir("passkey-unsaved");
    let mut s = Session::create_in(&dir, "a", PASSWORD).unwrap();
    s.add_passkey(new_login(), passkey("p", "u")).unwrap();
    let before = s.data.items.clone();
    // another computer saved the vault meanwhile
    let mut text = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    text.push('\n');
    std::fs::write(vault_path_in(&dir), &text).unwrap();
    assert!(s.add_passkey(new_login(), passkey("q", "u")).is_err());
    assert!(
        s.add_passkey(Keep::In(before[0].id.clone()), passkey("q", "u"))
            .is_err()
    );
    assert!(s.add_passkey(Keep::In("gone".into()), passkey("q", "u")).is_err());
    assert_eq!(s.data.items, before);
    assert_eq!(std::fs::read_to_string(vault_path_in(&dir)).unwrap(), text);
}

#[test]
fn a_login_that_cannot_be_saved_is_taken_back() {
    let dir = test_dir("login-unsaved");
    let mut s = Session::create_in(&dir, "a", PASSWORD).unwrap();
    let typed = |password| NewLogin {
        title: "example.com",
        url: "https://example.com",
        username: "anna",
        password,
    };
    s.save_login(None, &typed("one")).unwrap();
    let id = s.data.items[0].id.clone();
    s.save_login(Some(&id), &typed("two")).unwrap();
    let before = s.data.items.clone();
    // another computer saved the vault meanwhile
    let mut text = std::fs::read_to_string(vault_path_in(&dir)).unwrap();
    text.push('\n');
    std::fs::write(vault_path_in(&dir), &text).unwrap();
    assert!(s.save_login(None, &typed("three")).is_err());
    assert!(s.save_login(Some(&id), &typed("three")).is_err());
    assert!(s.save_login(Some("gone"), &typed("three")).is_err());
    assert_eq!(s.data.items, before);
    assert_eq!(std::fs::read_to_string(vault_path_in(&dir)).unwrap(), text);
}

#[test]
fn a_second_passkey_of_an_account_takes_the_place_of_the_first_and_no_other() {
    let mut s = Session::ephemeral(VaultData::new("a"));
    s.add_passkey(new_login(), passkey("first", "u")).unwrap();
    let id = s.data.items[0].id.clone();
    s.add_passkey(Keep::In(id.clone()), passkey("other", "someone else"))
        .unwrap();
    s.add_passkey(new_login(), passkey("second", "u")).unwrap();
    let all: Vec<_> = s.data.items.iter().flat_map(|i| &i.passkeys).collect();
    let seen: Vec<_> = all.iter().map(|p| (p.id.as_str(), p.replaced)).collect();
    assert_eq!(seen, [("first", true), ("other", false), ("second", false)]);

    s.data.items[0].archived = true;
    assert!(
        s.add_passkey(Keep::In(id), passkey("third", "x")).is_err(),
        "not into an archived login"
    );
    let copy = s.data.items[0].duplicate();
    assert!(copy.passkeys.is_empty() && copy.id != s.data.items[0].id);
}

#[test]
fn a_key_limited_to_a_server_makes_a_vault_earlier_versions_refuse() {
    let dir = test_dir("key-limit-format");
    let mut s = Session::create_in(&dir, "a", PASSWORD).unwrap();
    let sk = s.secret_key.clone();
    let mut item = Item::new(Category::SshKey, "");
    item.ssh = Some(crate::ssh::keys::generate(crate::vault::KeyGenType::Ed25519, 0, "k").unwrap());
    s.data.items.push(item);
    s.save().unwrap();
    assert_eq!(declared(&dir), 2);
    let limit = [crate::vault::SshServer {
        name: "git.example".into(),
        fingerprint: "SHA256:x".into(),
    }];
    s.data.items[0].ssh.as_mut().unwrap().servers = limit.to_vec();
    s.add_passkey(new_login(), passkey("p", "u")).unwrap();
    assert_eq!(declared(&dir), 4);
    drop(s);
    let mut s = Session::unlock_in(&dir, PASSWORD, &sk, false).unwrap();
    assert_eq!(s.data.items[0].ssh.as_ref().unwrap().servers, limit);
    s.data.items[0].ssh.as_mut().unwrap().servers.clear();
    s.save().unwrap();
    assert_eq!(declared(&dir), 3, "the passkey is still there");
}
