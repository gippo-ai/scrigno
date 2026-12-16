//! Where this device remembers the Secret Key, so only the master password has to be typed.
//!
//! The system keystore is used when there is one (macOS Keychain, Windows Credential Manager, the Secret
//! Service on Linux): the key then no longer sits in a file next to the vault, so copying or backing up the
//! data directory does not carry both secrets. Without a usable keystore it falls back to an owner-only file.
//! An older file is moved into the keystore on the next unlock, and removed once the keystore returns it.
//!
//! Tests never reach the real keystore: `system_store` is `None` under `cfg(test)` and the logic is
//! exercised against `keyring_core`'s in-memory mock store through the `*_with` functions.

use super::storage::{data_dir, device_key_path_in, stored_account_id, write_private};
use crate::crypto;
use keyring_core::{CredentialStore, Entry};
use std::path::Path;
use std::sync::Arc;
use zeroize::Zeroizing;

pub(super) type Store = Arc<CredentialStore>;

const SERVICE: &str = "Scrigno";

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
                "protected file in the data folder",
                "file protetto nella cartella dei dati"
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
    None
}

#[cfg(all(not(test), target_os = "macos"))]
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
    Entry::new_in_store(store, SERVICE, &format!("{kind}-{account_id}")).ok()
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
    let raw = std::fs::read_to_string(device_key_path_in(dir))
        .ok()
        .map(Zeroizing::new)?;
    let norm = crypto::normalize_secret_key(&raw)?;
    // a stale or planted file for another account would otherwise make every unlock fail with no way to type the right key
    if account_id.is_some_and(|id| norm[2..8] != *id) {
        return None;
    }
    Some((Zeroizing::new(norm), Location::File))
}

/// Remember `secret` (the formatted Secret Key): in the keystore when it takes it and returns it intact,
/// otherwise in the owner-only file. A leftover file is deleted once the keystore holds the key.
fn remember_with(store: Option<&Store>, dir: &Path, account_id: &str, secret: &str) -> std::io::Result<Location> {
    if let Some(store) = store
        && let Some(e) = entry(store, account_id)
        && e.set_password(secret).is_ok()
        && e.get_password()
            .map(Zeroizing::new)
            .is_ok_and(|back| back.as_str() == secret)
    {
        let _ = std::fs::remove_file(device_key_path_in(dir));
        return Ok(Location::Keystore);
    }
    write_private(&device_key_path_in(dir), secret)?;
    Ok(Location::File)
}

/// Remember the key if it is not already where it should be, upgrading a file to the keystore.
fn ensure_remembered_with(store: Option<&Store>, dir: &Path, account_id: &str, secret: &str) {
    let current = recall_with(store, dir, Some(account_id)).map(|(_, l)| l);
    let settled = current == Some(Location::Keystore) || (current == Some(Location::File) && store.is_none());
    if !settled {
        let _ = remember_with(store, dir, account_id, secret);
    }
}

/// Erase the key from the keystore and from disk, so the next unlock asks for it.
fn forget_with(store: Option<&Store>, dir: &Path, account_id: Option<&str>) {
    if let (Some(store), Some(id)) = (store, account_id)
        && let Some(e) = entry(store, id)
    {
        let _ = e.delete_credential();
    }
    let _ = std::fs::remove_file(device_key_path_in(dir));
}

// ---------------------------------------------------------------- what the rest of the app uses

/// The Secret Key this device remembers (normalised), so only the master password is typed.
pub fn device_secret_key() -> Option<Zeroizing<String>> {
    let dir = data_dir();
    recall_with(system_store(), &dir, stored_account_id(&dir).as_deref()).map(|(k, _)| k)
}

/// Where the Secret Key is remembered on this device, if anywhere.
pub fn device_key_location() -> Option<Location> {
    let dir = data_dir();
    recall_with(system_store(), &dir, stored_account_id(&dir).as_deref()).map(|(_, l)| l)
}

/// Make this device forget the Secret Key.
pub fn forget_device_key() {
    let dir = data_dir();
    forget_with(system_store(), &dir, stored_account_id(&dir).as_deref());
}

/// Forget this device's copy of the key for `account_id`, in `dir`.
pub(super) fn forget(dir: &Path, account_id: &str) {
    forget_with(system_store(), dir, Some(account_id));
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
    fn without_a_keystore_an_owner_only_file_is_used() {
        let d = dir("file");
        let (id, sk) = secret();
        assert_eq!(remember_with(None, &d, &id, &sk).unwrap(), Location::File);
        assert_eq!(recall_with(None, &d, Some(&id)).unwrap().1, Location::File);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(device_key_path_in(&d)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn an_old_file_moves_into_the_keystore_and_is_deleted() {
        let (store, d) = (mock(), dir("migrate"));
        let (id, sk) = secret();
        remember_with(None, &d, &id, &sk).unwrap();
        assert!(device_key_path_in(&d).exists());
        ensure_remembered_with(Some(&store), &d, &id, &sk);
        assert!(
            !device_key_path_in(&d).exists(),
            "the file goes once the keystore has the key"
        );
        assert_eq!(recall_with(Some(&store), &d, Some(&id)).unwrap().1, Location::Keystore);
    }

    #[test]
    fn a_keystore_that_cannot_be_used_falls_back_to_the_file() {
        let (store, d) = (mock(), dir("failing"));
        let (id, sk) = secret();
        let e = entry(&store, &id).unwrap();
        let cred: &keyring_core::mock::Cred = e.as_any().downcast_ref().unwrap();
        cred.set_error(keyring_core::Error::NoStorageAccess("denied".into()));
        assert_eq!(remember_with(Some(&store), &d, &id, &sk).unwrap(), Location::File);
        assert!(
            recall_with(Some(&store), &d, Some(&id)).is_some(),
            "found through the file"
        );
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
    fn forgetting_clears_both_places() {
        let (store, d) = (mock(), dir("forget"));
        let (id, sk) = secret();
        remember_with(Some(&store), &d, &id, &sk).unwrap();
        std::fs::write(device_key_path_in(&d), &sk).unwrap();
        forget_with(Some(&store), &d, Some(&id));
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

    /// Talks to the real macOS Keychain with a throwaway entry that it deletes again.
    /// Run by hand: `cargo test real_keychain -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "uses the real login keychain"]
    fn real_keychain_roundtrip() {
        let store: Store = apple_native_keyring_store::keychain::Store::new().unwrap();
        let (d, (id, sk)) = (dir("real-keychain"), secret());
        assert_eq!(remember_with(Some(&store), &d, &id, &sk).unwrap(), Location::Keystore);
        let (got, loc) = recall_with(Some(&store), &d, Some(&id)).unwrap();
        assert_eq!(
            (loc, got.as_str()),
            (Location::Keystore, crypto::normalize_secret_key(&sk).unwrap().as_str())
        );
        forget_with(Some(&store), &d, Some(&id));
        assert!(recall_with(Some(&store), &d, Some(&id)).is_none(), "the entry is gone");
    }
}
