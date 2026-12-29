//! Confirm deleting an item, a passkey or an attached file for good, or moving an item that has passkeys to the trash.

use crate::textsafe::short;
use crate::time::now;
use crate::ui::App;
use crate::ui::state::Doomed;
use crate::ui::widgets::{danger_button, tonal_button};
use eframe::egui;

/// What losing a passkey means, for the sites that go on expecting it.
fn passkey_warning() -> &'static str {
    t!(
        "The site goes on expecting its passkey: before you delete it, make sure you can sign in another way, and remove it \
         from your account there.",
        "Il sito continuerà ad aspettarsi la sua passkey: prima di eliminarla assicurati di poter accedere in un altro modo, \
         e rimuovila dal tuo account sul sito."
    )
}

impl App {
    pub(in crate::ui) fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(doomed) = self.confirm_delete.clone() else {
            return;
        };
        let (Doomed::Item(id) | Doomed::Passkey { item: id, .. } | Doomed::Attachment { item: id, .. }) = &doomed;
        let Some(item) = self.item(id) else {
            self.confirm_delete = None;
            return;
        };
        let title = item.title.clone();
        let has_passkeys = !item.passkeys.is_empty() && !matches!(doomed, Doomed::Attachment { .. });
        let files = item.attachments.len();
        let to_trash = matches!(doomed, Doomed::Item(_)) && item.trashed_at.is_none();
        let (heading, text, action) = match &doomed {
            Doomed::Passkey { id, .. } => {
                let site = item.passkeys.iter().find(|p| p.id == *id).map(|p| p.rp_id.clone());
                (
                    t!("Delete the passkey?", "Eliminare la passkey?"),
                    tf!(
                        "The passkey for “{}” will be deleted and cannot be recovered.",
                        "La passkey di «{}» verrà eliminata e non potrà essere recuperata.",
                        site.unwrap_or_default()
                    ),
                    t!("Delete", "Elimina"),
                )
            }
            Doomed::Attachment { id, .. } => {
                let name = item
                    .attachments
                    .iter()
                    .find(|a| a.id == *id)
                    .map(|a| short(&a.name, 60));
                (
                    t!("Delete the file?", "Eliminare il file?"),
                    tf!(
                        "“{}” will be deleted from the vault and cannot be recovered.",
                        "«{}» verrà eliminato dall'archivio e non potrà essere recuperato.",
                        name.unwrap_or_default()
                    ),
                    t!("Delete", "Elimina"),
                )
            }
            Doomed::Item(_) if to_trash => (
                t!("Move to the trash?", "Spostare nel cestino?"),
                tf!(
                    "“{title}” holds a passkey. In the trash it no longer signs in, and after 30 days it is deleted for good.",
                    "«{title}» contiene una passkey. Nel cestino non fa più accedere, e dopo 30 giorni viene eliminata per \
                     sempre."
                ),
                t!("Move to Trash", "Sposta nel cestino"),
            ),
            Doomed::Item(_) if files > 0 => (
                t!("Delete for good?", "Eliminare definitivamente?"),
                tf!(
                    "“{title}” will be deleted with its attached files ({files}), and cannot be recovered.",
                    "«{title}» verrà eliminato con i suoi file allegati ({files}) e non potrà essere recuperato."
                ),
                t!("Delete", "Elimina"),
            ),
            Doomed::Item(_) => (
                t!("Delete for good?", "Eliminare definitivamente?"),
                tf!(
                    "“{title}” will be deleted and cannot be recovered.",
                    "«{title}» verrà eliminato e non potrà essere recuperato."
                ),
                t!("Delete", "Elimina"),
            ),
        };
        let mut close = false;
        let mut go = false;
        egui::Window::new(heading)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(text);
                if has_passkeys {
                    ui.add_space(6.0);
                    ui.label(passkey_warning());
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if danger_button(ui, action).clicked() {
                        go = true;
                    }
                    if tonal_button(ui, None, t!("Cancel", "Annulla")).clicked() {
                        close = true;
                    }
                });
            });
        if go {
            match doomed {
                Doomed::Passkey { item, id } => {
                    if let Some(s) = self.session.as_mut() {
                        s.data.remove_passkey(&item, &id);
                    }
                }
                Doomed::Attachment { item, id } => {
                    if let Some(i) = self.item_mut(&item) {
                        i.attachments.retain(|a| a.id != id);
                        i.updated = now();
                    }
                }
                Doomed::Item(id) if to_trash => {
                    if let Some(i) = self.item_mut(&id) {
                        i.trashed_at = Some(now());
                    }
                    self.selected = None;
                }
                Doomed::Item(id) => {
                    if let Some(s) = self.session.as_mut() {
                        s.data.items.retain(|i| i.id != id);
                    }
                    self.selected = None;
                }
            }
            close = true;
            self.save();
        }
        if close {
            self.confirm_delete = None;
        }
    }
}
