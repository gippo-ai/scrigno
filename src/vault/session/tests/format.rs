//! Which formats a file may declare, and what is said of the others.

use super::super::super::storage::{Envelope, written_by_newer_version_in};

#[test]
fn a_vault_from_a_later_version_is_told_from_a_damaged_one() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/session-tests/newer");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(!written_by_newer_version_in(&dir), "no vault");
    // the layout of a later format is not known: only its number is read
    for (text, newer) in [
        (r#"{"format": 3}"#, true),
        (r#"{"format": 4294967296, "keyset": 7, "something": []}"#, true),
        (r#"{"format": 2}"#, false),
        (r#"{"format": 1, "account_name": "a"}"#, false),
        (r#"{"format": 0}"#, false),
        (r#"{"format": -3}"#, false),
        (r#"{"format": "3"}"#, false),
        ("[3]", false),
        ("damaged", false),
    ] {
        std::fs::write(dir.join("vault.scrigno"), text).unwrap();
        assert_eq!(written_by_newer_version_in(&dir), newer, "{text}");
        let why = Envelope::parse(text).err().expect("not a vault this version opens");
        assert_eq!(why.contains("newer version"), newer, "{text}: {why}");
    }
}
