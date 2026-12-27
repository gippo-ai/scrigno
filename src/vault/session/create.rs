//! Stage a new vault until the Emergency Kit is safe. Dropping it changes nothing on disk.
use super::{Session, data_dir, device_key, empty_sealed, vault_path_in};
use crate::crypto::{self, KdfParams};
use crate::vault::changes::Saved;
use crate::vault::{VaultData, password, storage};
use sha2::{Digest, Sha256};
use std::io;
use std::path::Path;
use zeroize::Zeroizing;

fn current(dir: &Path) -> io::Result<Option<Vec<u8>>> {
    match storage::read_bytes_limited(&vault_path_in(dir), storage::MAX_BYTES) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn fingerprint(existing: Option<&[u8]>) -> Option<[u8; 32]> {
    existing.map(|b| Sha256::digest(b).into())
}

impl Session {
    pub fn prepare_create(account_name: &str, password: &str, replace: bool) -> io::Result<Session> {
        Self::prepare_in(&data_dir(), account_name, password, replace)
    }

    pub(in crate::vault) fn prepare_in(
        dir: &Path,
        account_name: &str,
        password: &str,
        replace: bool,
    ) -> io::Result<Session> {
        password::check(password).map_err(io::Error::other)?;
        if account_name.len() > storage::MAX_ALIAS_BYTES {
            return Err(io::Error::other(t!(
                "Account name too long",
                "Nome account troppo lungo"
            )));
        }
        let previous = fingerprint(current(dir)?.as_deref());
        if previous.is_some() && !replace {
            return Err(io::Error::other(t!("A vault already exists", "Esiste già un archivio")));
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
            secret_key: secret,
            persist: false,
            rollback: None,
            disk_hash: previous,
            saved: Saved::default(),
        };
        s.rekey(password).map_err(std::io::Error::other)?;
        Ok(s)
    }

    pub fn finish_create(&mut self, remember: bool) -> io::Result<()> {
        let existing = current(&self.dir)?;
        if self.persist || self.dir.as_os_str().is_empty() || self.disk_hash != fingerprint(existing.as_deref()) {
            return Err(io::Error::other(t!(
                "Vault changed. Restart setup.",
                "Archivio modificato. Ripeti la configurazione."
            )));
        }
        if let Some(bytes) = existing {
            let kept = self.dir.join(format!(
                "vault.scrigno.before-create-{}-{}",
                crate::time::now(),
                crate::vault::new_id()
            ));
            storage::write_private_bytes(&kept, &bytes)?;
        }
        self.persist = true;
        if let Err(e) = self.save_inner() {
            self.persist = false;
            return Err(e);
        }
        if remember {
            let _ = device_key::remember(&self.dir, &self.account_id, &self.secret_key);
        }
        Ok(())
    }

    #[cfg(test)]
    pub(in crate::vault) fn create_in(dir: &Path, account_name: &str, password: &str) -> io::Result<Session> {
        let mut s = Self::prepare_in(dir, account_name, password, true)?;
        s.finish_create(true)?;
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::session::tests::test_dir;

    #[test]
    fn setup_waits_for_confirmation_and_refuses_external_changes() {
        let dir = test_dir("staged-setup");
        let file = vault_path_in(&dir);
        let mut draft = Session::prepare_in(&dir, "alias", "a long password", false).unwrap();
        assert!(!file.exists());
        std::fs::write(&file, b"another file").unwrap();
        assert!(draft.finish_create(true).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"another file");
        assert!(Session::prepare_in(&dir, "alias", "a long password", false).is_err());
        drop(Session::prepare_in(&dir, "alias", "a long password", true).unwrap());
        assert_eq!(std::fs::read(&file).unwrap(), b"another file");
    }
}
