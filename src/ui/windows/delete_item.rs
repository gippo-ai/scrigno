//! Confirm deleting an item for good.

use crate::ui::App;
use crate::ui::widgets::{danger_button, tonal_button};
use eframe::egui;

impl App {
    pub(in crate::ui) fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_delete.clone() else { return };
        let title = self.item(&id).map(|i| i.title.clone()).unwrap_or_default();
        let mut close = false;
        let mut purge = false;
        egui::Window::new(t!("Delete for good?", "Eliminare definitivamente?"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(tf!(
                    "“{title}” will be deleted and cannot be recovered.",
                    "«{title}» verrà eliminato e non potrà essere recuperato."
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if danger_button(ui, t!("Delete", "Elimina")).clicked() {
                        purge = true;
                    }
                    if tonal_button(ui, None, t!("Cancel", "Annulla")).clicked() {
                        close = true;
                    }
                });
            });
        if purge {
            if let Some(s) = self.session.as_mut() {
                s.data.items.retain(|i| i.id != id);
            }
            self.selected = None;
            close = true;
            self.save();
        }
        if close {
            self.confirm_delete = None;
        }
    }
}
