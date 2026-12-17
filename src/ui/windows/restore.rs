//! Restore the vault from a backup file: on a new machine, or after the current file was lost or damaged.

use crate::ui::App;
use crate::ui::state::{RestoreUi, Screen};
use crate::ui::theme::{danger, ink, muted};
use crate::ui::widgets::{primary_button, tonal_button};
use crate::vault::backup;
use crate::vault::{data_dir, stored_account_name, vault_exists};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn open_restore(&mut self) {
        self.restore_ui = Some(RestoreUi {
            path: String::new(),
            error: None,
            found: None,
        });
    }

    pub(in crate::ui) fn restore_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.restore_ui.take() else {
            return;
        };
        let replaces = vault_exists();
        let (mut check, mut restore, mut cancel) = (false, false, false);
        let mut open = true;
        egui::Window::new(t!("Restore from backup", "Ripristina da backup"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(500.0);
                ui.label(
                    RichText::new(t!(
                        "Choose a Scrigno backup file (scrigno-backup-….scrigno). After restoring, you unlock the vault \
                         with the master password and Secret Key it had when the backup was made.",
                        "Scegli un file di backup di Scrigno (scrigno-backup-….scrigno). Dopo il ripristino sbloccherai \
                         l'archivio con la password principale e la Secret Key che aveva quando è stato fatto il backup.",
                    ))
                    .size(12.0)
                    .color(muted()),
                );
                ui.add_space(6.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut state.path)
                        .hint_text(t!("path of the backup file", "percorso del file di backup"))
                        .desired_width(f32::INFINITY),
                );
                if edit.changed() {
                    state.found = None;
                    state.error = None;
                }
                if let Some(h) = &state.found {
                    let found = tf!(
                        "Account: {} · format {}",
                        "Account: {} · formato {}",
                        crate::textsafe::short(&h.account_name,64),
                        h.format
                    );
                    ui.label(RichText::new(found).color(ink()));
                    ui.label(RichText::new(t!(
                        "Format recognized. Authenticity is checked at unlock.",
                        "Formato riconosciuto. L’autenticità sarà verificata allo sblocco."
                    )).size(12.0).color(muted()));
                    if replaces {
                        ui.label(
                            RichText::new(t!(
                                "The current vault is kept as vault.scrigno.before-restore-… (with the time).",
                                "L'archivio attuale viene conservato come vault.scrigno.before-restore-… (con l'ora)."
                            ))
                                .size(12.0)
                                .color(ink()),
                        );
                    }
                }
                if let Some(e) = &state.error {
                    ui.label(RichText::new(e).color(danger()));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if state.found.is_some() {
                        if primary_button(ui, t!("Restore", "Ripristina")).clicked() {
                            restore = true;
                        }
                    } else if primary_button(ui, t!("Check the file", "Controlla il file")).clicked() {
                        check = true;
                    }
                    if tonal_button(ui, None, t!("Cancel", "Annulla")).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            return;
        }
        let path = std::path::PathBuf::from(state.path.trim());
        if check {
            match backup::inspect(&path) {
                Ok(h) => state.found = Some(h),
                Err(e) => state.error = Some(e),
            }
        }
        if restore && let Some(preview) = state.found.take() {
            match backup::restore_checked(&data_dir(), &path, &preview) {
                Ok(done) => {
                    self.account_hint = stored_account_name().unwrap_or_default();
                    self.screen = Screen::Lock;
                    self.focus_unlock = true;
                    self.use_other_sk = false;
                    self.remember_device = false;
                    self.lock_error = None;
                    self.refresh_device_key();
                    self.toast(tf!(
                        "Vault of {} restored: unlock it with the master password and the Secret Key",
                        "Archivio di {} ripristinato: sbloccalo con la password principale e la Secret Key",
                        crate::textsafe::short(&done.header.account_name, 64)
                    ));
                    return;
                }
                Err(e) => state.error = Some(tf!("Restore failed: {e}", "Ripristino non riuscito: {e}")),
            }
        }
        self.restore_ui = Some(state);
    }
}
