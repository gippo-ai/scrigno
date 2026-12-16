//! When backups happen, and what the window does about them: after changes (at most every half hour), at lock and at
//! quit. Where they go and how many are kept are settings; the copying itself is `vault::backup`.

use crate::idle::Activity;
use crate::time::fmt_time;
use crate::ui::App;
use crate::vault::backup;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The least time between automatic backups while the vault is open.
const INTERVAL: Duration = Duration::from_secs(30 * 60);
/// How long the list shown in the settings is trusted before the folder is read again.
const LIST_TTL: Duration = Duration::from_secs(5);

impl App {
    /// Make a backup if backups are on and the vault changed since the last one. `force` skips the half-hour wait
    /// (used at lock and at quit, when the session is about to go).
    pub(super) fn backup_if_due(&mut self, force: bool) {
        let Some(s) = self.session.as_ref().filter(|s| s.persist && s.rollback.is_none()) else {
            return;
        };
        let st = &s.data.settings;
        let since = self.backup_last.as_ref().map(Activity::elapsed);
        if backup::due(
            st.backup_enabled, &st.backup_dir, self.backup_rev, s.data.revision, since, INTERVAL, force,
        ) {
            self.run_backup();
        }
    }

    /// Make a backup now, whatever the schedule says.
    pub(super) fn run_backup(&mut self) {
        let Some(s) = self.session.as_ref().filter(|s| s.persist && s.rollback.is_none()) else {
            return;
        };
        let (folder, keep) = (
            PathBuf::from(s.data.settings.backup_dir.trim()),
            s.data.settings.backup_keep,
        );
        if folder.as_os_str().is_empty() {
            self.backup_msg = Some((
                false,
                t!("Choose a folder for the backups", "Scegli una cartella per i backup").into(),
            ));
            return;
        }
        let revision = s.data.revision;
        // whatever happens, do not try again every frame
        self.backup_last = Some(Activity::now());
        match s.backup_to(&folder) {
            Ok(_) => {
                let pruned = backup::prune(&folder, keep);
                self.backup_rev = Some(revision);
                self.backup_msg = Some((
                    true,
                    tf!(
                        "Last backup: {}{}",
                        "Ultimo backup: {}{}",
                        fmt_time(crate::time::now()),
                        if pruned > 0 {
                            tf!(" ({pruned} old ones deleted)", " ({pruned} vecchi eliminati)")
                        } else {
                            String::new()
                        }
                    ),
                ));
            }
            Err(e) => {
                self.backup_msg = Some((false, tf!("Backup failed: {e}", "Backup non riuscito: {e}")));
                self.toast(tf!("Backup failed: {e}", "Backup non riuscito: {e}"));
            }
        }
        self.backup_list_at = None;
    }

    /// Delete every backup in the folder (only files named as backups).
    pub(super) fn delete_backups(&mut self) {
        let Some(folder) = self
            .session
            .as_ref()
            .map(|s| PathBuf::from(s.data.settings.backup_dir.trim()))
        else {
            return;
        };
        let n = backup::delete_all(&folder);
        self.backup_rev = None;
        self.backup_msg = Some((
            true,
            if n == 1 {
                t!("1 backup deleted", "1 backup eliminato").into()
            } else {
                tf!("{n} backups deleted", "{n} backup eliminati")
            },
        ));
        self.backup_list_at = None;
    }

    /// The backups in the configured folder, read again when the list is a few seconds old.
    pub(super) fn backup_files(&mut self) -> Vec<backup::BackupFile> {
        let stale = self.backup_list_at.is_none_or(|t| t.elapsed() > LIST_TTL);
        if stale {
            let folder = self
                .session
                .as_ref()
                .map(|s| PathBuf::from(s.data.settings.backup_dir.trim()));
            self.backup_list = folder
                .filter(|f| !f.as_os_str().is_empty())
                .map(|f| backup::list(&f))
                .unwrap_or_default();
            self.backup_list_at = Some(Instant::now());
        }
        self.backup_list.clone()
    }
}
