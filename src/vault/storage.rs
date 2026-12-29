//! Where the vault lives on disk and the envelope it is written in.

use crate::crypto::{self, KdfParams, Sealed};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The format of a vault without passkeys. Format 1 (PBKDF2, no associated data) is still read, and rewritten as this
/// one on the first unlock.
pub(super) const BASIC: u32 = 2;
/// The format of a vault that holds a passkey: laid out like the basic one, under a number that earlier versions refuse.
/// They would read the contents, not know the passkeys, and lose them at the next save.
pub(super) const WITH_PASSKEYS: u32 = 3;
/// The format of a vault with an SSH key limited to some servers, with or without passkeys. An earlier version would lift
/// the limit in silence.
pub(super) const WITH_KEY_LIMITS: u32 = 4;
/// The format of a vault with a file attached to an item, with or without the others. An earlier version would lose the file at
/// its next save.
pub(super) const WITH_ATTACHMENTS: u32 = 5;
/// The newest file format this build reads.
const NEWEST: u32 = WITH_ATTACHMENTS;
pub(super) const MAX_BYTES: u64 = 256 * 1024 * 1024;
pub(super) const MAX_ALIAS_BYTES: usize = 4096;

#[derive(Serialize, Deserialize)]
pub(crate) struct Envelope {
    pub(super) format: u32,
    pub(super) account_name: String,
    pub(super) account_id: String,
    pub(super) kdf: KdfParams,
    /// Vault key wrapped with the unlock key.
    pub(super) keyset: Sealed,
    /// Vault contents encrypted with the vault key.
    pub(super) data: Sealed,
}

impl Envelope {
    /// Structural checks only. The account is untrusted until both tags verify.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        use base64::{Engine, engine::general_purpose::STANDARD as B64};
        let invalid = t!("Invalid vault header", "Intestazione dell'archivio non valida");
        if text.len() as u64 > MAX_BYTES {
            return Err(invalid.into());
        }
        if is_newer(text) {
            return Err(t!(
                "This vault was written by a newer version of Scrigno: update Scrigno to open it.",
                "Questo archivio è stato scritto da una versione più recente di Scrigno: aggiorna Scrigno per aprirlo."
            )
            .into());
        }
        let env: Self = serde_json::from_str(text).map_err(|_| invalid)?;
        if !(1..=NEWEST).contains(&env.format) {
            return Err(tf!(
                "Unsupported vault format (version {})",
                "Formato non supportato (versione {})",
                env.format
            ));
        }
        let nonce_ok = |n: &str| n.len() == 16 && B64.decode(n).is_ok_and(|v| v.len() == 12);
        if (env.format == 1) != env.kdf.is_legacy()
            || env.account_name.len() > MAX_ALIAS_BYTES
            || env.account_id.len() != 6
            || !env.account_id.bytes().all(|b| crypto::SECRET_KEY_ALPHABET.contains(&b))
            || !nonce_ok(&env.keyset.nonce)
            || !nonce_ok(&env.data.nonce)
            || env.keyset.data.len() != 64
            || !B64.decode(&env.keyset.data).is_ok_and(|v| v.len() == 48)
            || env.data.data.len() < 24
            || !env.data.data.len().is_multiple_of(4)
        {
            return Err(invalid.into());
        }
        env.kdf.validate()?;
        Ok(env)
    }

    /// Associated data for the part named `purpose` ("keyset" or "data").
    pub(super) fn aad(&self, purpose: &str) -> Vec<u8> {
        header_aad(self.format, purpose, &self.account_name, &self.account_id, &self.kdf)
    }
}

/// Whether a vault file says that its format is one only a later version knows. Nothing else in it is looked at, because
/// the rest may have changed too. Like everything readable before unlocking, it is what the file claims, not a fact.
fn is_newer(text: &str) -> bool {
    #[derive(Deserialize)]
    struct Version {
        format: u64,
    }
    // a list would be read as the fields in order
    text.trim_start().starts_with('{') && serde_json::from_str::<Version>(text).is_ok_and(|v| v.format > NEWEST.into())
}

/// Whether the vault in the data directory was written by a later version, which this one cannot open.
pub fn written_by_newer_version() -> bool {
    written_by_newer_version_in(&data_dir())
}

pub(super) fn written_by_newer_version_in(dir: &Path) -> bool {
    read_small(&vault_path_in(dir), MAX_BYTES).is_ok_and(|text| is_newer(&text))
}

/// The visible header, bound to every ciphertext of a file from format 2 on: editing the account, the KDF
/// parameters or the format, or swapping the two sealed parts, makes decryption fail. Format 1 had none.
///
/// The key set is bound to the basic format whichever of the later ones the file declares: it is wrapped again only when
/// the master password is typed, and a vault becomes one with passkeys, or stops being one, without it. The contents are
/// bound to the declared number, so changing that by hand still makes them fail to open.
pub(super) fn header_aad(format: u32, purpose: &str, account_name: &str, account_id: &str, kdf: &KdfParams) -> Vec<u8> {
    if format < 2 {
        return Vec::new();
    }
    let format = if purpose == "keyset" { BASIC } else { format };
    crypto::aad(&[
        b"scrigno/vault",
        &format.to_be_bytes(),
        purpose.as_bytes(),
        account_name.as_bytes(),
        account_id.as_bytes(),
        kdf.alg.as_bytes(),
        &kdf.iterations.to_be_bytes(),
        &kdf.memory_kib.to_be_bytes(),
        &kdf.lanes.to_be_bytes(),
        kdf.salt.as_bytes(),
    ])
}

pub fn data_dir() -> PathBuf {
    if let Ok(h) = std::env::var("SCRIGNO_HOME") {
        return PathBuf::from(h);
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Scrigno")
}

pub(super) fn vault_path_in(dir: &Path) -> PathBuf {
    dir.join("vault.scrigno")
}
pub(super) fn device_key_path_in(dir: &Path) -> PathBuf {
    dir.join("device-secret-key")
}
/// Where this device records the newest vault revision it has seen, alongside the keystore.
pub(super) fn revision_path_in(dir: &Path) -> PathBuf {
    dir.join("vault.scrigno.revision")
}
/// Where the untouched format 1 file is kept when it is upgraded.
pub(super) fn legacy_backup_path_in(dir: &Path) -> PathBuf {
    dir.join("vault.scrigno.v1.bak")
}

pub(super) fn vault_path() -> PathBuf {
    vault_path_in(&data_dir())
}

pub fn vault_exists() -> bool {
    vault_path().exists()
}

pub fn stored_account_name() -> Option<String> {
    let s = read_small(&vault_path(), MAX_BYTES).ok()?;
    let e = Envelope::parse(&s).ok()?;
    Some(e.account_name)
}

/// The account id of the vault in the data directory, readable without unlocking: the first block of the Secret Key.
pub fn stored_account_id_here() -> Option<String> {
    stored_account_id(&data_dir())
}

/// The account id in the vault header (the first block of the Secret Key), readable without unlocking.
pub(super) fn stored_account_id(dir: &Path) -> Option<String> {
    let s = read_small(&vault_path_in(dir), MAX_BYTES).ok()?;
    let e = Envelope::parse(&s).ok()?;
    Some(e.account_id)
}

/// Bound the bytes actually consumed, even if the file grows during a read.
pub(super) fn read_small(path: &Path, max: u64) -> std::io::Result<String> {
    String::from_utf8(read_bytes_limited(path, max)?)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid UTF-8"))
}

/// A file the person chose, wherever a link leads. Only a plain file: a named pipe or a device could keep the window waiting for
/// ever.
pub fn read_file(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    read_bytes_limited(&path.canonicalize()?, max)
}

pub(super) fn read_bytes_limited(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Error, ErrorKind, Read};
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > max {
        return Err(Error::new(ErrorKind::InvalidData, "invalid local file"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Error::new(ErrorKind::InvalidData, "invalid local file"));
    }
    let mut buf = Vec::new();
    file.take(max + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max {
        return Err(Error::new(ErrorKind::InvalidData, "oversize file"));
    }
    Ok(buf)
}

/// Writes `content` readable by the owner only. The file is created with mode 0600 (never briefly
/// world-readable) and moved into place, so an existing file with looser permissions is replaced too.
pub fn write_private(path: &std::path::Path, content: &str) -> std::io::Result<()> {
    write_private_bytes(path, content.as_bytes())
}

/// Like `write_private`, for bytes that need not be text.
///
/// The temporary file has a name of its own (hidden, with a random part), so it can neither collide with another write
/// next to the same target nor delete a file a person keeps beside it, and it is removed again if anything fails, so a
/// failed export never leaves its secret behind as `*.tmp`.
pub fn write_private_bytes(path: &std::path::Path, content: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut nonce = [0u8; 8];
    crate::crypto::random::fill(&mut nonce);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{:016x}.tmp", u64::from_le_bytes(nonce)));
    let written = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&tmp)?;
        file.write_all(content)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    // make the rename itself durable, so a crash cannot bring back the old file
    #[cfg(unix)]
    if let Some(p) = path.parent() {
        let _ = std::fs::File::open(p).and_then(|d| d.sync_all());
    }
    Ok(())
}

#[cfg(test)]
mod write_tests {
    use super::write_private;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("scrigno-write-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_failed_write_leaves_no_temporary_file_behind() {
        let d = dir("fail");
        // the target is a directory, so the final rename must fail after the secret was written
        let target = d.join("export.csv");
        std::fs::create_dir(&target).unwrap();
        assert!(write_private(&target, "secret,password\n").is_err());
        let leftovers: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();
        assert_eq!(
            leftovers,
            vec![std::ffi::OsString::from("export.csv")],
            "only the directory, no *.tmp"
        );
    }

    #[test]
    fn writing_never_touches_a_neighbouring_file_or_shares_a_temporary_name() {
        let d = dir("neighbours");
        // a person keeps `export.tmp` next to `export.csv`; targets that differ only by extension must not collide
        std::fs::write(d.join("export.tmp"), "mine").unwrap();
        write_private(&d.join("export.csv"), "a").unwrap();
        write_private(&d.join("vault.scrigno.revision"), "1").unwrap();
        write_private(&d.join("vault.scrigno.before-restore"), "2").unwrap();
        assert_eq!(std::fs::read_to_string(d.join("export.tmp")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(d.join("vault.scrigno.revision")).unwrap(), "1");
        assert_eq!(
            std::fs::read_to_string(d.join("vault.scrigno.before-restore")).unwrap(),
            "2"
        );
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::write_private;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn private_files_are_owner_only() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/perm-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("secret.csv");
        write_private(&path, "a").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        // an existing file with loose permissions is replaced by an owner-only one
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&path, "b").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "b");
    }
}
