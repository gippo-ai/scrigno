//! The "backup" card of the settings page.

use super::settings_card;
use crate::time::fmt_time;
use crate::ui::theme::{danger, good, ink, muted};
use crate::ui::widgets::check_box;
use crate::ui::widgets::combo_box;
use crate::vault::Settings;
use crate::vault::backup::BackupFile;
use eframe::egui::{self, RichText};

/// What the person chose on the card.
pub(super) enum Choice {
    None,
    BackupNow,
    DeleteAll,
}

pub(super) fn backup_card(
    ui: &mut egui::Ui,
    st: &mut Settings,
    message: Option<&(bool, String)>,
    files: &[BackupFile],
    confirm_delete: bool,
) -> Choice {
    let mut choice = Choice::None;
    settings_card(ui, "Backup", |ui| {
        check_box(
            ui,
            &mut st.backup_enabled,
            t!(
                "Make backup copies of the vault",
                "Fai copie di sicurezza dell'archivio"
            ),
        );
        ui.label(
            RichText::new(t!(
                "Each copy is the vault file, already encrypted: it opens only with the master password and the Secret \
                 Key, so the folder can live on another disk or a sync service. A copy is made after changes (at most \
                 every half hour), at lock and at quit.",
                "Ogni copia è il file dell'archivio già cifrato: si apre solo con la password principale e la Secret Key, \
                 quindi la cartella può stare su un altro disco o su un servizio di sincronizzazione. Viene fatta dopo le \
                 modifiche (al massimo ogni mezz'ora), al blocco e all'uscita."
            ))
            .size(12.0)
            .color(muted()),
        );
        ui.horizontal(|ui| {
            ui.label(t!("Folder", "Cartella"));
            ui.add(
                egui::TextEdit::singleline(&mut st.backup_dir)
                    .hint_text(t!("path of the backup folder", "percorso della cartella dei backup"))
                    .desired_width(320.0),
            );
        });
        ui.horizontal(|ui| {
            ui.label(t!("Copies to keep", "Copie da tenere"));
            combo_box("backup-keep")
                .selected_text(st.backup_keep.to_string())
                .show_ui(ui, |ui| {
                    for n in [3usize, 5, 10, 30, 100] {
                        ui.selectable_value(&mut st.backup_keep, n, n.to_string());
                    }
                });
        });
        ui.horizontal(|ui| {
            if ui.button(t!("Back up now", "Esegui un backup ora")).clicked() {
                choice = Choice::BackupNow;
            }
            let label = if confirm_delete {
                t!("Confirm: delete all backups", "Conferma: elimina tutti i backup")
            } else {
                t!("Delete all backups…", "Elimina tutti i backup…")
            };
            if ui.button(label).clicked() {
                choice = Choice::DeleteAll;
            }
        });
        if let Some((ok, m)) = message {
            ui.label(RichText::new(m).color(if *ok { good() } else { danger() }));
        }
        if !files.is_empty() {
            ui.add_space(4.0);
            for f in files.iter().take(5) {
                ui.label(
                    RichText::new(tf!(
                        "{} · revision {} · {} KB",
                        "{} · revisione {} · {} KB",
                        fmt_time(f.time),
                        f.revision,
                        f.size.div_ceil(1024)
                    ))
                    .size(12.0)
                    .color(ink()),
                );
            }
            if files.len() > 5 {
                ui.label(
                    RichText::new(tf!("… and {} more", "… e altri {}", files.len() - 5))
                        .size(12.0)
                        .color(muted()),
                );
            }
        }
        ui.label(
            RichText::new(t!(
                "Changing the master password or rotating the Secret Key does not touch copies already made: they still \
                 open with the old one. Delete them if you no longer want them.",
                "Cambiare la password principale o ruotare la Secret Key non riguarda le copie già fatte: restano \
                 apribili con la vecchia. Eliminale se non le vuoi più."
            ))
            .size(12.0)
            .color(muted()),
        );
    });
    choice
}
