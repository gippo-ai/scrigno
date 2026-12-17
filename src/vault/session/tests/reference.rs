//! Synthetic interoperability vectors produced by scripts/verify-vault-vectors.py.
use super::*;

const PASSWORD: &str = "  Citta\u{300} di prova 2026  ";
const V1: &str = include_str!("../../../../tests/vectors/format-1.json");
const V2: &str = include_str!("../../../../tests/vectors/format-2.json");

fn secret() -> String {
    format!("A3ABCDEF{}", "2".repeat(26))
}

#[test]
fn reference_envelopes_authenticate_migrate_and_resave() {
    for (name, fixture) in [("reference-v1", V1), ("reference-v2", V2)] {
        let dir = test_dir(name);
        write_private(&vault_path_in(&dir), fixture).unwrap();
        let mut session = Session::unlock_in(&dir, PASSWORD, &secret(), false).unwrap();
        assert_eq!(session.data.account_name, "Caffè");
        assert_eq!(session.data.vaults[0].name, "Vector");
        assert_eq!(session.data.revision, if name == "reference-v1" { 8 } else { 7 });
        assert_eq!(read_envelope(&dir)["format"], 2);
        session.data.vaults[0].name = "Rust output".into();
        session.save().unwrap();
        let fresh = Session::unlock_in(&dir, PASSWORD, &secret(), false).unwrap();
        assert_eq!(fresh.data.vaults[0].name, "Rust output");
    }
}

#[test]
fn valid_but_modified_aad_and_ciphertexts_fail_without_disk_side_effects() {
    let dir = test_dir("reference-tamper");
    for (field, replacement) in [
        ("/account_name", "CAFFÈ"), // same KDF input, different authenticated bytes
        ("/keyset/nonce", "AAAAAAAAAAAAAAAA"),
        ("/data/nonce", "AAAAAAAAAAAAAAAA"),
        ("/kdf/salt", "AAECAwQFBgcICQoLDA0OAA=="),
    ] {
        let mut v: serde_json::Value = serde_json::from_str(V2).unwrap();
        *v.pointer_mut(field).unwrap() = replacement.into();
        let text = v.to_string();
        write_private(&vault_path_in(&dir), &text).unwrap();
        assert!(Session::unlock_in(&dir, PASSWORD, &secret(), true).is_err(), "{field}");
        assert_eq!(std::fs::read_to_string(vault_path_in(&dir)).unwrap(), text);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }
}

#[test]
fn invalid_headers_never_select_a_keychain_account_or_pass_restore_preview() {
    use crate::vault::{backup, storage};
    let dir = test_dir("reference-header");
    for (field, replacement) in [
        ("/account_id", "ABCDEF-extra"),
        ("/account_name", &"a".repeat(4097)),
        ("/account_id", "ABCD01"),
        ("/keyset/nonce", "AAAAAAAAAAAAAA=="),
        ("/data/nonce", "AAAAAAAAAAAAAA=="),
        ("/keyset/data", "A"),
        ("/kdf/salt", &"A".repeat(4096)),
    ] {
        let mut v: serde_json::Value = serde_json::from_str(V2).unwrap();
        *v.pointer_mut(field).unwrap() = replacement.into();
        let file = vault_path_in(&dir);
        write_private(&file, &v.to_string()).unwrap();
        assert!(storage::stored_account_id(&dir).is_none());
        assert!(backup::inspect(&file).is_err());
    }
}

#[test]
fn oversized_files_and_symlinks_are_refused() {
    use crate::vault::{backup, storage};
    let dir = test_dir("oversize");
    let file = vault_path_in(&dir);
    std::fs::File::create(&file)
        .unwrap()
        .set_len(storage::MAX_BYTES + 1)
        .unwrap();
    assert!(backup::inspect(&file).is_err());
    assert!(Session::unlock_in(&dir, PASSWORD, &secret(), true).is_err());
    std::fs::remove_file(&file).unwrap();
    #[cfg(unix)]
    {
        let other = dir.join("other");
        write_private(&other, V2).unwrap();
        std::os::unix::fs::symlink(&other, &file).unwrap();
        assert!(backup::inspect(&file).is_err());
        assert!(storage::stored_account_id(&dir).is_none());
        assert!(Session::unlock_in(&dir, PASSWORD, &secret(), true).is_err());
    }
}
