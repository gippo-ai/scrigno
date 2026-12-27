//! Merging another copy of this vault into the open one: reading it, showing what would happen, and saving the result.
//! The rules are in `vault::merge`.

use super::{Session, file_hash, pending_rollback};
use crate::time;
use crate::vault::changes::Saved;
use crate::vault::merge::{Merged, merge};
use crate::vault::storage::{BASIC, Envelope, MAX_BYTES, read_small, vault_path_in, write_private};
use crate::vault::{VaultData, new_id};
use std::io;
use std::path::Path;

/// Another copy of this vault, read and authenticated.
pub struct Copy {
    pub(super) data: VaultData,
    hash: [u8; 32],
}

impl Copy {
    /// One that is on no disk (for the picture taken by checks).
    pub fn ephemeral(data: VaultData) -> Self {
        Copy { data, hash: [0; 32] }
    }

    /// SHA-256 of the file, to tell one copy from another.
    pub fn fingerprint(&self) -> [u8; 32] {
        self.hash
    }
}

impl Session {
    /// The vault file, when it is a copy that went on elsewhere: what a service that syncs the folder leaves when both
    /// computers saved. `None` when it is the file this session wrote, or not one it can open.
    pub fn conflicting_copy(&self) -> Option<Copy> {
        if !self.persist || self.rollback.is_some() {
            return None;
        }
        let copy = self.read_copy(&vault_path_in(&self.dir)).ok()?;
        (self.disk_hash != Some(copy.hash)).then_some(copy)
    }

    /// Read another copy of this vault. It must be sealed under the keys held here, which only this vault's copies are.
    pub fn read_copy(&self, path: &Path) -> Result<Copy, String> {
        let text = read_small(path, MAX_BYTES).map_err(|e| match e.kind() {
            io::ErrorKind::InvalidData => {
                t!("Not a Scrigno vault file", "Non è un file archivio di Scrigno").to_string()
            }
            _ => tf!("The file cannot be read: {e}", "Il file non è leggibile: {e}"),
        })?;
        let env = Envelope::parse(&text)?;
        if env.account_id != self.account_id {
            return Err(t!(
                "This file is the vault of another account. To bring its items here, export and import them.",
                "Questo file è l'archivio di un altro account. Per portarne qui gli elementi, esportali e importali."
            )
            .into());
        }
        if env.format < BASIC || env.keyset.nonce != self.keyset.nonce || env.keyset.data != self.keyset.data {
            return Err(t!(
                "This copy is from before or after a change of the master password or of the Secret Key, so it has other keys and cannot be merged.",
                "Questa copia è di prima o dopo un cambio della password principale o della Secret Key: ha altre chiavi e non si può unire."
            )
            .into());
        }
        let damaged = t!("Damaged vault", "Archivio danneggiato");
        let plain = self.open(&env).ok_or(damaged)?;
        Ok(Copy {
            data: serde_json::from_slice(&plain).map_err(|_| damaged)?,
            hash: file_hash(&text),
        })
    }

    /// What merging `copy` would do. Changes nothing.
    pub fn preview_merge(&self, copy: &Copy) -> Merged {
        self.merged_with(copy).1
    }

    fn merged_with(&self, copy: &Copy) -> (VaultData, Merged) {
        let mut ours = self.data.clone();
        // what was changed since the last save counts too
        self.saved.mark(&mut ours, time::now());
        merge(&ours, &copy.data)
    }

    /// Merge `copy` and save. The version that is replaced on disk is kept beside the vault, and so is the one open here
    /// when it is not that. Gives what was done; when it cannot be saved, nothing has changed.
    pub fn merge(&mut self, copy: &Copy) -> Result<Merged, String> {
        if !self.persist {
            return Err(t!("the vault is not saved on disk", "l'archivio non è salvato su disco").into());
        }
        if self.rollback.is_some() {
            return Err(pending_rollback().into());
        }
        let live = read_small(&vault_path_in(&self.dir), MAX_BYTES).map_err(|e| {
            tf!(
                "the vault on disk cannot be read: {e}",
                "l'archivio su disco non è leggibile: {e}"
            )
        })?;
        let on_disk = file_hash(&live);
        let conflict = self.disk_hash != Some(on_disk);
        if conflict && on_disk != copy.hash {
            return Err(t!(
                "The vault file changed again. Check the copy once more.",
                "Il file dell'archivio è cambiato di nuovo. Controlla ancora la copia."
            )
            .into());
        }
        let kept = |e: io::Error| {
            tf!(
                "the previous version cannot be kept: {e}",
                "impossibile conservare la versione precedente: {e}"
            )
        };
        // a name of its own each time, so that a second merge cannot overwrite what the first kept
        let name = format!("vault.scrigno.before-merge-{}-{}", time::now(), new_id());
        write_private(&self.dir.join(&name), &live).map_err(kept)?;
        if conflict {
            let ours = self.sealed().map_err(kept)?;
            write_private(&self.dir.join(format!("{name}-here")), &ours).map_err(kept)?;
        }

        let (data, report) = self.merged_with(copy);
        // what came from the other copy was changed there and then, not here and now
        let before = (
            std::mem::replace(&mut self.saved, Saved::of(&data)),
            std::mem::replace(&mut self.data, data),
        );
        if let Err(e) = self.save_inner() {
            (self.saved, self.data) = before;
            return Err(e.to_string());
        }
        Ok(report)
    }
}
