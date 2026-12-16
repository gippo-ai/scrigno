//! An unlocked vault: create, unlock, save, change password, and upgrade from the legacy file format.

#[cfg(test)]
mod tests;

use super::VaultData;
use super::device_key;
use super::revision;
use super::storage::{Envelope, FORMAT, data_dir, header_aad, legacy_backup_path_in, vault_path_in, write_private};
use crate::crypto::{self, KdfParams, Sealed};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// The vault opened with a lower revision than the newest this device has seen: it was replaced by an older copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rollback {
    /// Newest revision this device had opened.
    pub seen: u64,
    /// Revision of the file that was just opened.
    pub found: u64,
}

/// An unlocked session: the decrypted vault plus the key to save it again.
pub struct Session {
    pub data: VaultData,
    vault_key: Zeroizing<[u8; 32]>,
    /// Directory holding the vault file (the data directory, or a test directory).
    dir: PathBuf,
    /// Account name as written in the file header (it is part of the associated data, so it never changes).
    account_name: String,
    account_id: String,
    kdf: KdfParams,
    keyset: Sealed,
    pub secret_key: Zeroizing<String>,
    pub persist: bool,
    /// Set when the vault looks older than one already seen here. Nothing is saved, and the SSH agent stays
    /// shut, until the person accepts it (`accept_rollback`) or locks.
    pub rollback: Option<Rollback>,
    /// SHA-256 of the vault file as this session last read or wrote it. A file with the same revision but other
    /// bytes was written by someone else (a second device whose copy a sync service put here).
    disk_hash: Option<[u8; 32]>,
}

fn file_hash(text: &str) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(text.as_bytes()).into()
}

/// Why a vault older than one already seen may not be written until the person accepts it.
fn pending_rollback() -> &'static str {
    t!(
        "vault awaiting confirmation: older than one already opened",
        "archivio in attesa di conferma: più vecchio di uno già aperto"
    )
}

impl Session {
    pub fn create(account_name: &str, password: &str) -> std::io::Result<Session> {
        Self::create_in(&data_dir(), account_name, password)
    }

    pub(super) fn create_in(dir: &Path, account_name: &str, password: &str) -> std::io::Result<Session> {
        super::password::check(password).map_err(std::io::Error::other)?;
        // a new account replaces the file: never lose the one that is there
        if let Ok(existing) = std::fs::read(vault_path_in(dir)) {
            let kept = dir.join(format!("vault.scrigno.before-create-{}", crate::time::now()));
            super::storage::write_private_bytes(&kept, &existing)?;
        }
        let account_id = crypto::new_account_id();
        let secret = Zeroizing::new(crypto::new_secret_key(&account_id));
        let mut s = Session {
            data: VaultData::new(account_name),
            vault_key: crypto::random_key(),
            dir: dir.to_path_buf(),
            account_name: account_name.to_string(),
            account_id,
            kdf: KdfParams::fresh(),
            keyset: empty_sealed(),
            secret_key: secret.clone(),
            persist: true,
            rollback: None,
            disk_hash: None,
        };
        s.rekey(password).map_err(std::io::Error::other)?;
        // the key first: if this device cannot keep it, nothing is written, rather than a vault whose Secret Key
        // was never shown to anyone
        device_key::remember(dir, &s.account_id, &secret)?;
        s.save_inner()?;
        Ok(s)
    }

    /// Open the vault. With `remember`, this device keeps the Secret Key (in the keystore when it can)
    /// so the next unlock needs only the password; without it nothing about the device is changed.
    pub fn unlock(password: &str, secret_key: &str, remember: bool) -> Result<Session, String> {
        Self::unlock_in(&data_dir(), password, secret_key, remember)
    }

    pub(super) fn unlock_in(dir: &Path, password: &str, secret_key: &str, remember: bool) -> Result<Session, String> {
        let text = std::fs::read_to_string(vault_path_in(dir)).map_err(|e| e.to_string())?;
        let env: Envelope = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if env.format == 0 || env.format > FORMAT {
            return Err(tf!(
                "Unsupported vault format (version {}): update Scrigno",
                "Formato dell'archivio non supportato (versione {}): aggiorna Scrigno",
                env.format
            ));
        }
        // The format fixes the algorithm. A format 2 file claiming the legacy KDF is a downgrade attempt.
        if (env.format == 1) != env.kdf.is_legacy() {
            return Err(t!("Inconsistent vault header", "Intestazione dell'archivio incoerente").into());
        }
        let norm = Zeroizing::new(
            crypto::normalize_secret_key(secret_key).ok_or(t!("Invalid Secret Key", "Secret Key non valida"))?,
        );
        if norm[2..8] != env.account_id {
            return Err(t!(
                "This Secret Key belongs to another account",
                "Questa Secret Key appartiene a un altro account"
            )
            .into());
        }
        let unlock = crypto::derive_unlock_key(password, &norm, &env.account_name, &env.kdf)?;
        let wrong = t!("Wrong master password", "Password principale errata");
        let damaged = t!("Damaged vault", "Archivio danneggiato");
        let vk = crypto::open_aad(&unlock, &env.keyset, &env.aad("keyset")).ok_or(wrong)?;
        let vault_key = Zeroizing::new(<[u8; 32]>::try_from(vk.as_slice()).map_err(|_| damaged)?);
        let plain = crypto::open_aad(&vault_key, &env.data, &env.aad("data")).ok_or(damaged)?;
        let mut data: VaultData = serde_json::from_slice(&plain).map_err(|e| e.to_string())?;
        data.purge_trash();
        if remember {
            device_key::ensure_remembered(dir, &env.account_id, &crypto::format_secret_key(&norm));
        }
        let seen = revision::seen(dir, &env.account_id);
        let rollback = (data.revision < seen).then_some(Rollback {
            seen,
            found: data.revision,
        });
        if rollback.is_none() && data.revision > seen {
            revision::record(dir, &env.account_id, data.revision);
        }
        let upgrade = env.format < FORMAT;
        let mut s = Session {
            data,
            vault_key,
            dir: dir.to_path_buf(),
            account_name: env.account_name,
            account_id: env.account_id,
            kdf: env.kdf,
            keyset: env.keyset,
            secret_key: Zeroizing::new(crypto::format_secret_key(&norm)),
            persist: true,
            rollback,
            disk_hash: Some(file_hash(&text)),
        };
        if upgrade {
            s.upgrade(&text, password)?;
        }
        Ok(s)
    }

    /// In-memory session (sample data for the picture taken by checks).
    pub fn ephemeral(data: VaultData) -> Session {
        let account_id = crypto::new_account_id();
        let secret = Zeroizing::new(crypto::new_secret_key(&account_id));
        Session {
            account_name: data.account_name.clone(),
            data,
            vault_key: crypto::random_key(),
            dir: PathBuf::new(),
            account_id,
            kdf: KdfParams::fresh(),
            keyset: empty_sealed(),
            secret_key: secret,
            persist: false,
            rollback: None,
            disk_hash: None,
        }
    }

    /// Save the vault. Refuses when the file on disk is newer than this session's copy (another process or device
    /// saved in the meantime), so the later save cannot silently erase the earlier one.
    pub fn save(&mut self) -> std::io::Result<()> {
        if self.persist
            && self.rollback.is_none()
            && let Some(why) = self.disk_conflict()
        {
            return Err(std::io::Error::other(why));
        }
        self.save_inner()
    }

    /// Why this session must not write the vault file: the file on disk is not one this session can account for.
    /// `None` when there is no file yet, or it is this session's own last write (or older).
    fn disk_conflict(&self) -> Option<String> {
        #[derive(serde::Deserialize)]
        struct OnDisk {
            #[serde(default)]
            revision: u64,
        }
        let text = match std::fs::read_to_string(vault_path_in(&self.dir)) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => {
                return Some(tf!(
                    "the vault on disk cannot be read: {e}",
                    "l'archivio su disco non è leggibile: {e}"
                ));
            }
        };
        let Ok(env) = serde_json::from_str::<Envelope>(&text) else {
            return Some(
                t!(
                    "the vault file on disk is not valid",
                    "il file dell'archivio su disco non è valido"
                )
                .into(),
            );
        };
        if env.account_id != self.account_id {
            return Some(
                t!(
                    "the vault file on disk belongs to another account",
                    "il file dell'archivio su disco appartiene a un altro account"
                )
                .into(),
            );
        }
        let Some(plain) = crypto::open_aad(&self.vault_key, &env.data, &env.aad("data")) else {
            return Some(
                t!(
                    "the vault file was changed elsewhere (different password or key): reopen Scrigno",
                    "il file dell'archivio è stato cambiato altrove (password o chiave diverse): riapri Scrigno"
                )
                .into(),
            );
        };
        let on_disk = serde_json::from_slice::<OnDisk>(&plain).map_or(0, |d| d.revision);
        // the same revision is a conflict too when the bytes are not the ones this session read or wrote
        let replaced = on_disk == self.data.revision && self.disk_hash.is_some_and(|h| h != file_hash(&text));
        (on_disk > self.data.revision || replaced).then(|| {
            tf!(
                "the vault file was changed by another process or device (revision {on_disk}, here {}): \
                 reopen Scrigno before saving, or those changes would be lost",
                "il file dell'archivio è stato modificato da un altro processo o dispositivo (revisione {on_disk}, qui {}): \
                 riapri Scrigno prima di salvare, o quelle modifiche andrebbero perse",
                self.data.revision
            )
        })
    }

    /// Write the vault file without the check for a newer one: for the moments the keys change (creating, upgrading,
    /// changing the password, rotating the key), when the file on disk is sealed under keys this session no longer has.
    fn save_inner(&mut self) -> std::io::Result<()> {
        if !self.persist {
            return Ok(());
        }
        if self.rollback.is_some() {
            return Err(std::io::Error::other(pending_rollback()));
        }
        self.data.revision += 1;
        if let Err(e) = self.write_file() {
            // nothing was saved, so the revision did not advance
            self.data.revision -= 1;
            return Err(e);
        }
        revision::record(&self.dir, &self.account_id, self.data.revision);
        Ok(())
    }

    /// Seal the contents as they are (revision included) and write the vault file. No checks: callers decide.
    fn write_file(&mut self) -> std::io::Result<()> {
        let plain = Zeroizing::new(serde_json::to_vec(&self.data).expect("json"));
        let aad = self.aad("data");
        let env = Envelope {
            format: FORMAT,
            account_name: self.account_name.clone(),
            account_id: self.account_id.clone(),
            kdf: self.kdf.clone(),
            keyset: self.keyset.clone(),
            data: crypto::seal_aad(&self.vault_key, &plain, &aad),
        };
        let text = serde_json::to_string_pretty(&env).expect("json");
        write_private(&vault_path_in(&self.dir), &text)?;
        self.disk_hash = Some(file_hash(&text));
        Ok(())
    }

    /// Whether `text` is this vault's file in a state this session can open: the same account, and its contents
    /// authenticate under the vault key held here. It is how a copy is checked before it is trusted as a backup.
    pub fn can_open(&self, text: &str) -> bool {
        let Ok(env) = serde_json::from_str::<Envelope>(text) else {
            return false;
        };
        env.account_id == self.account_id && crypto::open_aad(&self.vault_key, &env.data, &env.aad("data")).is_some()
    }

    /// Copy the vault file, after checking that it is intact, into `folder` as a backup. Returns the new file.
    pub fn backup_to(&self, folder: &std::path::Path) -> Result<PathBuf, String> {
        if !self.persist {
            return Err(t!("the vault is not saved on disk", "l'archivio non è salvato su disco").into());
        }
        let live = std::fs::read_to_string(vault_path_in(&self.dir)).map_err(|e| e.to_string())?;
        if !self.can_open(&live) {
            return Err(t!(
                "the vault file fails verification: no backup made",
                "il file dell'archivio non supera la verifica: backup non eseguito"
            )
            .into());
        }
        super::backup::write(&self.dir, folder, crate::time::now(), self.data.revision)
    }

    /// The person chose to keep working with an older vault: this device now takes its revision as the current one.
    pub fn accept_rollback(&mut self) {
        if let Some(r) = self.rollback.take() {
            revision::lower_to(&self.dir, &self.account_id, r.found);
        }
    }

    /// Whether `password` is the master password of this vault. Reads nothing from disk and changes nothing.
    pub fn verify_password(&self, password: &str) -> bool {
        let Some(norm) = crypto::normalize_secret_key(&self.secret_key) else {
            return false;
        };
        crypto::derive_unlock_key(password, &norm, &self.account_name, &self.kdf)
            .is_ok_and(|unlock| crypto::open_aad(&unlock, &self.keyset, &self.aad("keyset")).is_some())
    }

    /// Change the master password. The vault key changes with it: otherwise anyone holding an earlier copy of the
    /// file, the old password and the Secret Key could still open that copy's key and, with it, everything saved since.
    pub fn change_password(&mut self, new_password: &str) -> std::io::Result<()> {
        super::password::check(new_password).map_err(std::io::Error::other)?;
        if self.persist
            && let Some(why) = self.disk_conflict()
        {
            return Err(std::io::Error::other(why));
        }
        let before = (self.vault_key.clone(), self.kdf.clone(), self.keyset.clone());
        self.vault_key = crypto::random_key();
        let result = self
            .rekey(new_password)
            .map_err(std::io::Error::other)
            .and_then(|()| self.save_inner());
        if result.is_err() {
            (self.vault_key, self.kdf, self.keyset) = before;
        }
        result
    }

    /// Replace the Secret Key with a new one and the vault key with a new random one, so the old Emergency Kit, any
    /// recovery shares made from it, and a copy of this device's keystore entry stop working. The master password
    /// is checked first. Returns the new Secret Key, formatted, to be shown and saved right away.
    ///
    /// Copies of the vault file made before the rotation still open with the old Secret Key; this cannot reach them.
    pub fn rotate_secret_key(&mut self, password: &str) -> Result<Zeroizing<String>, String> {
        if self.rollback.is_some() {
            return Err(pending_rollback().into());
        }
        if !self.verify_password(password) {
            return Err(t!("Wrong master password", "Password principale errata").into());
        }
        if let Some(why) = self.disk_conflict() {
            return Err(why);
        }
        // keep what is needed to put everything back if the new file cannot be written
        let before = (
            self.secret_key.clone(),
            self.vault_key.clone(),
            self.kdf.clone(),
            self.keyset.clone(),
            self.data.recovery.take(),
        );
        self.secret_key = Zeroizing::new(crypto::new_secret_key(&self.account_id));
        self.vault_key = crypto::random_key();
        let result = self
            .rekey(password)
            .and_then(|()| self.save_inner().map_err(|e| e.to_string()));
        if let Err(e) = result {
            (
                self.secret_key, self.vault_key, self.kdf, self.keyset, self.data.recovery,
            ) = before;
            return Err(tf!("Rotation failed: {e}", "Rotazione non riuscita: {e}"));
        }
        if self.persist && device_key::remember(&self.dir, &self.account_id, &self.secret_key).is_err() {
            // never leave the old key on this device: it would be refused at the next unlock
            device_key::forget(&self.dir, &self.account_id);
        }
        Ok(self.secret_key.clone())
    }

    /// Rewrite a legacy file as the current format: keep the original beside it, then re-wrap under a
    /// fresh Argon2id unlock key and a new vault key. The original stays untouched if anything fails.
    fn upgrade(&mut self, original: &str, password: &str) -> Result<(), String> {
        let fail = |e: &dyn std::fmt::Display| {
            tf!(
                "Format upgrade failed: {e}",
                "Aggiornamento del formato non riuscito: {e}"
            )
        };
        // an earlier legacy backup is never overwritten: this one goes beside it, with the time in its name
        let mut backup = legacy_backup_path_in(&self.dir);
        if backup.exists() {
            backup.set_extension(format!("bak-{}", crate::time::now()));
        }
        write_private(&backup, original).map_err(|e| fail(&e))?;
        self.vault_key = crypto::random_key();
        self.rekey(password).map_err(|e| fail(&e))?;
        if self.rollback.is_none() {
            return self.save_inner().map_err(|e| fail(&e));
        }
        // The vault is older than one this device has opened. Refusing the upgrade would leave it impossible to open,
        // so the same contents are rewritten in the new format at the *same* revision, and the device's counter is
        // left alone: the next unlock flags it again until the person accepts it (`accept_rollback`).
        self.write_file().map_err(|e| fail(&e))
    }

    /// New salt and KDF parameters at the current cost, and the vault key re-wrapped under them.
    fn rekey(&mut self, password: &str) -> Result<(), String> {
        let norm = Zeroizing::new(
            crypto::normalize_secret_key(&self.secret_key).ok_or(t!("Invalid Secret Key", "Secret Key non valida"))?,
        );
        let kdf = KdfParams::fresh();
        let unlock = crypto::derive_unlock_key(password, &norm, &self.account_name, &kdf)?;
        let aad = header_aad(FORMAT, "keyset", &self.account_name, &self.account_id, &kdf);
        self.keyset = crypto::seal_aad(&unlock, &*self.vault_key, &aad);
        self.kdf = kdf;
        Ok(())
    }

    fn aad(&self, purpose: &str) -> Vec<u8> {
        header_aad(FORMAT, purpose, &self.account_name, &self.account_id, &self.kdf)
    }
}

fn empty_sealed() -> Sealed {
    Sealed {
        nonce: String::new(),
        data: String::new(),
    }
}
