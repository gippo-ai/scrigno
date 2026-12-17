//! Where this device remembers the Secret Key, so only the master password has to be typed.
//!
//! The system keystore is used when there is one (macOS Keychain, Windows Credential Manager, the Secret
//! Service on Linux): the key then no longer sits in a file next to the vault, so copying or backing up the
//! data directory does not carry both secrets. Without a usable keystore new keys are never cached.
//! An older file is moved into the keystore on the next unlock, and removed once the keystore returns it.
//!
//! Only the opt-in macOS integration test uses a real keystore. Test entries always have an
//! isolated service name, never the application's production namespace.

use super::storage::{data_dir, device_key_path_in, stored_account_id};
use crate::crypto;
use keyring_core::{CredentialStore, Entry};
use std::path::Path;
use std::sync::Arc;
use zeroize::Zeroizing;

pub(super) type Store = Arc<CredentialStore>;

#[cfg(not(test))]
fn service() -> &'static str {
    "Scrigno"
}

#[cfg(test)]
fn service() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| format!("Scrigno.tests.{}", crate::vault::new_id()))
}

#[cfg(all(test, target_os = "macos"))]
mod real_keychain;

/// Where the Secret Key is remembered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Location {
    /// The operating system's keystore.
    Keystore,
    /// An owner-only file in the data directory.
    File,
}

impl Location {
    pub fn label(self) -> &'static str {
        match self {
            Location::Keystore => t!("system keychain", "portachiavi del sistema"),
            Location::File => t!(
                "legacy plaintext file beside the vault",
                "vecchio file in chiaro accanto all'archivio"
            ),
        }
    }
}

/// The platform's keystore, opened once. `None` when the platform has none or it is not reachable
/// (no Secret Service daemon on a headless Linux box, for instance).
#[cfg(not(test))]
pub(super) fn system_store() -> Option<&'static Store> {
    static STORE: std::sync::OnceLock<Option<Store>> = std::sync::OnceLock::new();
    STORE.get_or_init(native_store).as_ref()
}

#[cfg(test)]
pub(super) fn system_store() -> Option<&'static Store> {
    #[cfg(target_os = "macos")]
    if real_keychain::ACTIVE.get() {
        static STORE: std::sync::OnceLock<Store> = std::sync::OnceLock::new();
        return Some(STORE.get_or_init(|| native_store().expect("login keychain")));
    }
    None
}

#[cfg(target_os = "macos")]
fn native_store() -> Option<Store> {
    let s: Store = apple_native_keyring_store::keychain::Store::new().ok()?;
    Some(s)
}

#[cfg(all(not(test), windows))]
fn native_store() -> Option<Store> {
    let s: Store = windows_native_keyring_store::Store::new().ok()?;
    Some(s)
}

#[cfg(all(not(test), target_os = "linux"))]
fn native_store() -> Option<Store> {
    let s: Store = zbus_secret_service_keyring_store::Store::new().ok()?;
    Some(s)
}

#[cfg(all(not(test), not(any(target_os = "macos", windows, target_os = "linux"))))]
fn native_store() -> Option<Store> {
    None
}

/// A keystore entry of this device for one account; `kind` names what it holds ("secret-key", "revision").
pub(super) fn entry_for(store: &Store, kind: &str, account_id: &str) -> Option<Entry> {
    Entry::new_in_store(store, service(), &format!("{kind}-{account_id}")).ok()
}

fn entry(store: &Store, account_id: &str) -> Option<Entry> {
    entry_for(store, "secret-key", account_id)
}

/// The remembered Secret Key (normalised) and where it came from. The keystore is tried first, but only
/// for the account whose id the vault header names, and an entry for a different account is ignored.
fn recall_with(store: Option<&Store>, dir: &Path, account_id: Option<&str>) -> Option<(Zeroizing<String>, Location)> {
    if let (Some(store), Some(id)) = (store, account_id)
        && let Some(e) = entry(store, id)
        && let Ok(raw) = e.get_password().map(Zeroizing::new)
        && let Some(norm) = crypto::normalize_secret_key(&raw)
        && norm[2..8] == *id
    {
        return Some((Zeroizing::new(norm), Location::Keystore));
    }
    let raw = Zeroizing::new(super::storage::read_small(&device_key_path_in(dir), 256).ok()?);
    let norm = crypto::normalize_secret_key(&raw)?;
    // a stale or planted file for another account would otherwise make every unlock fail with no way to type the right key
    if account_id.is_some_and(|id| norm[2..8] != *id) {
        return None;
    }
    Some((Zeroizing::new(norm), Location::File))
}

/// Cache only in a verified system store. Never replace a different account's recovery material.
fn remember_with(store: Option<&Store>, dir: &Path, account_id: &str, secret: &str) -> std::io::Result<Location> {
    if let Some(store) = store
        && let Some(e) = entry(store, account_id)
        && e.set_password(secret).is_ok()
        && e.get_password()
            .map(Zeroizing::new)
            .is_ok_and(|back| back.as_str() == secret)
    {
        remove_matching_file(dir, secret);
        return Ok(Location::Keystore);
    }
    Err(std::io::Error::other("system keystore unavailable"))
}

fn remove_matching_file(dir: &Path, secret: &str) {
    if let Some((old, _)) = recall_with(None, dir, None)
        && crypto::normalize_secret_key(secret).map(Zeroizing::new).as_ref() == Some(&old)
    {
        let _ = std::fs::remove_file(device_key_path_in(dir));
    }
}

fn ensure_remembered_with(store: Option<&Store>, dir: &Path, account_id: &str, secret: &str) {
    if let Some((saved, Location::Keystore)) = recall_with(store, dir, Some(account_id))
        && crypto::normalize_secret_key(secret).map(Zeroizing::new).as_ref() == Some(&saved)
    {
        remove_matching_file(dir, secret);
    } else {
        let _ = remember_with(store, dir, account_id, secret);
    }
}

/// Only remove a credential matching the authenticated session. A stale vault (or a swapped
/// header on disk) must not be able to delete another account's credential.
fn forget_with(store: Option<&Store>, dir: &Path, id: &str, secret: &str) -> bool {
    let Some(expected) = crypto::normalize_secret_key(secret).map(Zeroizing::new) else {
        return false;
    };
    if &expected[2..8] != id {
        return false;
    }
    let removed = match store {
        Some(s) => entry(s, id).is_some_and(|e| match e.get_password().map(Zeroizing::new) {
            Err(keyring_core::Error::NoEntry) => true,
            Ok(raw) if crypto::normalize_secret_key(&raw).map(Zeroizing::new).as_ref() == Some(&expected) => {
                e.delete_credential().is_ok()
                    && matches!(e.get_password().map(Zeroizing::new), Err(keyring_core::Error::NoEntry))
            }
            _ => false,
        }),
        None => false,
    };
    remove_matching_file(dir, secret);
    let no_file = match std::fs::symlink_metadata(device_key_path_in(dir)) {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(_) => recall_with(None, dir, None).is_some_and(|(other, _)| other != expected),
    };
    removed && no_file
}

pub(super) fn forget(dir: &Path, id: &str, secret: &str) -> bool {
    forget_with(system_store(), dir, id, secret)
}

/// On macOS query only the attributes of this specific login keychain item when locked.
#[cfg(target_os = "macos")]
fn has_entry(store: &Store, id: &str) -> bool {
    let name = format!("secret-key-{id}");
    let query = std::collections::HashMap::from([("service", service()), ("user", name.as_str())]);
    store.search(&query).is_ok_and(|entries| !entries.is_empty())
}

/// Lock screen hint only. Secret bytes are never retained in window state.
pub fn device_key_hint() -> Option<Location> {
    let dir = data_dir();
    let id = stored_account_id(&dir)?;
    #[cfg(target_os = "macos")]
    {
        if system_store().is_some_and(|s| has_entry(s, &id)) {
            return Some(Location::Keystore);
        }
        recall_with(None, &dir, Some(&id)).map(|(_, location)| location)
    }
    #[cfg(not(target_os = "macos"))]
    recall_with(system_store(), &dir, Some(&id)).map(|(_, location)| location)
}

pub(super) fn recalled(dir: &Path, id: &str) -> Option<Zeroizing<String>> {
    recall_with(system_store(), dir, Some(id)).map(|(key, _)| key)
}

/// A residual plaintext copy takes precedence over a successful keystore read in the UI.
pub(super) fn location(dir: &Path, id: &str, secret: &str) -> Option<Location> {
    let expected = Zeroizing::new(crypto::normalize_secret_key(secret)?);
    if recall_with(None, dir, Some(id)).is_some_and(|(key, _)| key == expected) {
        return Some(Location::File);
    }
    recall_with(system_store(), dir, Some(id))
        .filter(|(key, _)| key == &expected)
        .map(|(_, location)| location)
}

/// Rotate a cached key without opting a device back in after Forget.
pub(super) fn replace(dir: &Path, account_id: &str, old: &str, new: &str) {
    let store = system_store();
    if let Some((saved, _)) = recall_with(store, dir, Some(account_id))
        && crypto::normalize_secret_key(old).map(Zeroizing::new).as_ref() == Some(&saved)
        && remember_with(store, dir, account_id, new).is_err()
        && let Some(e) = store.and_then(|s| entry(s, account_id))
    {
        let _ = e.delete_credential();
    }
    remove_matching_file(dir, old);
}

pub(super) fn remember(dir: &Path, account_id: &str, secret: &str) -> std::io::Result<Location> {
    remember_with(system_store(), dir, account_id, secret)
}

pub(super) fn ensure_remembered(dir: &Path, account_id: &str, secret: &str) {
    ensure_remembered_with(system_store(), dir, account_id, secret);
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
            .join("target/device-key-tests")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn secret() -> (String, String) {
        let id = crypto::new_account_id();
        (id.clone(), crypto::new_secret_key(&id))
    }

    #[test]
    fn keystore_is_preferred_and_leaves_no_file() {
        let (store, d) = (mock(), dir("keystore"));
        let (id, sk) = secret();
        assert_eq!(remember_with(Some(&store), &d, &id, &sk).unwrap(), Location::Keystore);
        assert!(!device_key_path_in(&d).exists(), "no plaintext copy beside the vault");
        let (got, loc) = recall_with(Some(&store), &d, Some(&id)).unwrap();
        assert_eq!(loc, Location::Keystore);
        assert_eq!(got.as_str(), crypto::normalize_secret_key(&sk).unwrap());
    }

    #[test]
    fn without_a_keystore_no_secret_is_written() {
        let d = dir("file");
        let (id, sk) = secret();
        assert!(remember_with(None, &d, &id, &sk).is_err());
        assert!(!device_key_path_in(&d).exists());
    }

    #[test]
    fn unrelated_legacy_key_is_preserved() {
        let (store, d) = (mock(), dir("preserve"));
        let (id, sk) = secret();
        let (_, old) = secret();
        std::fs::write(device_key_path_in(&d), &old).unwrap();
        remember_with(Some(&store), &d, &id, &sk).unwrap();
        assert_eq!(std::fs::read_to_string(device_key_path_in(&d)).unwrap(), old);
    }

    #[test]
    fn an_old_file_moves_into_the_keystore_and_is_deleted() {
        let (store, d) = (mock(), dir("migrate"));
        let (id, sk) = secret();
        std::fs::write(device_key_path_in(&d), &sk).unwrap();
        assert!(device_key_path_in(&d).exists());
        ensure_remembered_with(Some(&store), &d, &id, &sk);
        assert!(
            !device_key_path_in(&d).exists(),
            "the file goes once the keystore has the key"
        );
        assert_eq!(recall_with(Some(&store), &d, Some(&id)).unwrap().1, Location::Keystore);
    }

    #[test]
    fn denied_keystore_does_not_create_plaintext() {
        let (store, d) = (mock(), dir("failing"));
        let (id, sk) = secret();
        let e = entry(&store, &id).unwrap();
        let cred: &keyring_core::mock::Cred = e.as_any().downcast_ref().unwrap();
        cred.set_error(keyring_core::Error::NoStorageAccess("denied".into()));
        assert!(remember_with(Some(&store), &d, &id, &sk).is_err());
        assert!(!device_key_path_in(&d).exists());
    }

    #[test]
    fn migration_failure_preserves_the_only_legacy_copy() {
        let d = dir("migration-unavailable");
        let (id, sk) = secret();
        std::fs::write(device_key_path_in(&d), &sk).unwrap();
        ensure_remembered_with(None, &d, &id, &sk);
        assert_eq!(std::fs::read_to_string(device_key_path_in(&d)).unwrap(), sk);
    }

    #[test]
    fn a_stale_keystore_key_is_replaced_after_verified_unlock() {
        let (store, d) = (mock(), dir("stale"));
        let (id, old) = secret();
        let new = crypto::new_secret_key(&id);
        remember_with(Some(&store), &d, &id, &old).unwrap();
        ensure_remembered_with(Some(&store), &d, &id, &new);
        let (got, loc) = recall_with(Some(&store), &d, Some(&id)).unwrap();
        assert_eq!(loc, Location::Keystore);
        assert_eq!(got.as_str(), crypto::normalize_secret_key(&new).unwrap());
    }

    #[test]
    fn an_entry_for_another_account_is_ignored() {
        let (store, d) = (mock(), dir("other-account"));
        let (id, sk) = secret();
        let (other_id, _) = secret();
        // a key of account `id` planted under the entry name of `other_id`
        entry(&store, &other_id).unwrap().set_password(&sk).unwrap();
        assert!(recall_with(Some(&store), &d, Some(&other_id)).is_none());
        assert!(recall_with(Some(&store), &d, Some(&id)).is_none());
    }

    #[test]
    fn forget_rejects_a_different_generation_of_the_same_account() {
        let (store, d) = (mock(), dir("wrong-generation"));
        let (id, sk) = secret();
        remember_with(Some(&store), &d, &id, &sk).unwrap();
        assert!(!forget_with(Some(&store), &d, &id, &crypto::new_secret_key(&id)));
        assert!(recall_with(Some(&store), &d, Some(&id)).is_some());
    }

    #[test]
    fn forgetting_clears_both_places() {
        let (store, d) = (mock(), dir("forget"));
        let (id, sk) = secret();
        remember_with(Some(&store), &d, &id, &sk).unwrap();
        std::fs::write(device_key_path_in(&d), &sk).unwrap();
        assert!(forget_with(Some(&store), &d, &id, &sk));
        assert!(recall_with(Some(&store), &d, Some(&id)).is_none());
        assert!(!device_key_path_in(&d).exists());
    }

    #[test]
    fn garbage_in_the_keystore_is_not_a_key() {
        let (store, d) = (mock(), dir("garbage"));
        let (id, _) = secret();
        entry(&store, &id).unwrap().set_password("not a secret key").unwrap();
        assert!(recall_with(Some(&store), &d, Some(&id)).is_none());
    }

    #[test]
    fn a_key_file_of_another_account_is_ignored() {
        let d = dir("file-other-account");
        let (id, _) = secret();
        let (_, other_sk) = secret();
        std::fs::write(device_key_path_in(&d), &other_sk).unwrap();
        assert!(recall_with(None, &d, Some(&id)).is_none(), "not this account's key");
        // without knowing the account (no vault header yet) the file still counts
        assert!(recall_with(None, &d, None).is_some());
    }
}
