//! Backups of the vault file, and restoring from one.
//!
//! A backup is a verified copy of the vault file, which is already sealed: it holds nothing readable beyond its header
//! (account name and key-derivation parameters), so it can safely sit in a cloud-synced folder or on another disk, and
//! opens only with the master password and the Secret Key. Restoring puts a backup in the data directory; whether it is
//! older than what this device has seen is then decided where it always is, at unlock (the rollback warning).
//!
//! Two rules guard the person's files. Only files named exactly as backups are named are ever listed, pruned or deleted,
//! so pointing the setting at a folder that holds anything else is harmless. And restoring never loses the current
//! vault: it is kept beside the restored one first, under a name that is never reused.
//!
//! A backup made before a password change or a Secret Key rotation still opens with the old password and key. The
//! person is told so, and `delete_all` exists for it.

#[cfg(test)]
mod tests;

use super::storage::{Envelope, FORMAT, vault_path_in, write_private, write_private_bytes};
use std::path::{Path, PathBuf};

const PREFIX: &str = "scrigno-backup-";
const SUFFIX: &str = ".scrigno";
/// The biggest vault file read for a backup or restore. A larger one is not a vault.
const MAX_BYTES: u64 = 256 * 1024 * 1024;
/// Where the current vault is kept while a restore replaces it.
const BEFORE_RESTORE: &str = "vault.scrigno.before-restore";

/// A backup found in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupFile {
    pub path: PathBuf,
    /// When it was made (Unix seconds), as named.
    pub time: i64,
    /// The vault revision it holds, as named.
    pub revision: u64,
    pub size: u64,
}

/// What a vault file says about itself without opening it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub account_name: String,
    pub account_id: String,
    pub format: u32,
}

/// The file name of a backup: `scrigno-backup-<unix time>-r<revision>.scrigno`.
fn file_name(time: i64, revision: u64) -> String {
    format!("{PREFIX}{time}-r{revision}{SUFFIX}")
}

/// Read a backup's time and revision from its file name; `None` for any other name.
fn parse_name(name: &str) -> Option<(i64, u64)> {
    let middle = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    let (time, revision) = middle.split_once("-r")?;
    let digits = |s: &str| !s.is_empty() && s.len() <= 19 && s.bytes().all(|b| b.is_ascii_digit());
    (digits(time) && digits(revision)).then_some(())?;
    Some((time.parse().ok()?, revision.parse().ok()?))
}

fn not_a_vault() -> String {
    t!("not a Scrigno vault file", "non è un file archivio di Scrigno").into()
}

fn read_limited(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(not_a_vault());
    }
    std::fs::read_to_string(path).map_err(|_| not_a_vault())
}

/// Read what the text of a vault file says about itself, and refuse anything that is not one.
pub fn inspect_text(text: &str) -> Result<Header, String> {
    let env: Envelope = serde_json::from_str(text).map_err(|_| not_a_vault())?;
    if env.format == 0 || env.format > FORMAT {
        return Err(tf!(
            "unsupported vault format (version {})",
            "formato dell'archivio non supportato (versione {})",
            env.format
        ));
    }
    if (env.format == 1) != env.kdf.is_legacy() {
        return Err(t!("inconsistent vault header", "intestazione dell'archivio incoerente").into());
    }
    env.kdf.validate()?;
    Ok(Header {
        account_name: env.account_name,
        account_id: env.account_id,
        format: env.format,
    })
}

/// What a vault file at `path` says about itself.
pub fn inspect(path: &Path) -> Result<Header, String> {
    inspect_text(&read_limited(path)?)
}

/// Copy the vault file in `data_dir` into `folder` as a new backup, and check what was written. Returns its path.
pub fn write(data_dir: &Path, folder: &Path, time: i64, revision: u64) -> Result<PathBuf, String> {
    let text = read_limited(&vault_path_in(data_dir))?;
    inspect_text(&text)?;
    std::fs::create_dir_all(folder).map_err(|e| tf!("backup folder: {e}", "cartella dei backup: {e}"))?;
    let path = folder.join(file_name(time, revision));
    write_private(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    // what is on disk must be what was meant to be: read it back
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        let _ = std::fs::remove_file(&path);
        return Err(t!(
            "the written copy does not match the original",
            "la copia scritta non coincide con l'originale"
        )
        .into());
    }
    Ok(path)
}

/// The backups in `folder`, newest first. Files with any other name are not listed.
pub fn list(folder: &Path) -> Vec<BackupFile> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return vec![];
    };
    let mut found: Vec<BackupFile> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let (time, revision) = parse_name(e.file_name().to_str()?)?;
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            Some(BackupFile {
                path: e.path(),
                time,
                revision,
                size: meta.len(),
            })
        })
        .collect();
    found.sort_by(|a, b| b.time.cmp(&a.time).then(b.revision.cmp(&a.revision)));
    found
}

/// Keep the newest `keep` backups (at least one) and delete the rest. Returns how many were deleted.
pub fn prune(folder: &Path, keep: usize) -> usize {
    list(folder)
        .into_iter()
        .skip(keep.max(1))
        .filter(|b| std::fs::remove_file(&b.path).is_ok())
        .count()
}

/// Delete every backup in `folder`. Returns how many were deleted.
pub fn delete_all(folder: &Path) -> usize {
    list(folder)
        .into_iter()
        .filter(|b| std::fs::remove_file(&b.path).is_ok())
        .count()
}

/// Whether an automatic backup is due: backups are on, there is a folder, the vault changed since the last backup, and
/// (unless `force`, used at lock and quit when the session is about to go) enough time has passed since it.
pub fn due(
    enabled: bool,
    folder: &str,
    last_revision: Option<u64>,
    revision: u64,
    since_last: Option<std::time::Duration>,
    interval: std::time::Duration,
    force: bool,
) -> bool {
    enabled
        && !folder.trim().is_empty()
        && last_revision != Some(revision)
        && (force || since_last.is_none_or(|elapsed| elapsed >= interval))
}

/// What a restore did.
#[derive(Debug, PartialEq, Eq)]
pub struct Restored {
    pub header: Header,
    /// Where the vault that was replaced is kept, if there was one.
    pub kept_previous: Option<PathBuf>,
}

/// Put the backup at `backup` in place as the vault of `data_dir`. A vault already there is kept first, under a name of its
/// own (`vault.scrigno.before-restore-<time>`, never reused, so a second restore cannot overwrite what the first saved); if it
/// parses and belongs to another account, the restore is refused. A damaged current vault is kept as it is and replaced: that
/// is what a restore is for. Nothing is changed unless the backup passes its checks.
///
/// The backup's header is not authenticated here (that needs the password), so this cannot tell a genuine backup from a
/// planted one with the right account id; unlocking decides, and the kept vault is the way back.
pub fn restore(data_dir: &Path, backup: &Path) -> Result<Restored, String> {
    let text = read_limited(backup)?;
    let header = inspect_text(&text)?;
    let live = vault_path_in(data_dir);
    let mut kept_previous = None;
    if live.exists() {
        let current = std::fs::read(&live).map_err(|e| tf!("current vault: {e}", "archivio attuale: {e}"))?;
        if let Ok(current_text) = std::str::from_utf8(&current)
            && let Ok(current_header) = inspect_text(current_text)
            && current_header.account_id != header.account_id
        {
            return Err(t!(
                "this backup belongs to another account",
                "questo backup appartiene a un altro account"
            )
            .into());
        }
        let now = crate::time::now();
        let kept = (0u32..)
            .map(|n| {
                data_dir.join(format!(
                    "{BEFORE_RESTORE}-{now}{}",
                    if n == 0 { String::new() } else { format!("-{n}") }
                ))
            })
            .find(|p| !p.exists())
            .expect("an unused name exists");
        write_private_bytes(&kept, &current).map_err(|e| format!("{}: {e}", kept.display()))?;
        kept_previous = Some(kept);
    }
    write_private(&live, &text).map_err(|e| format!("{}: {e}", live.display()))?;
    Ok(Restored { header, kept_previous })
}
