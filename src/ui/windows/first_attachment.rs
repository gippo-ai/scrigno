//! Before the first file of a vault: older versions will not open it any more.

use crate::ui::App;
use crate::ui::widgets::{primary_button, tonal_button};
use eframe::egui;

impl App {
    pub(in crate::ui) fn first_attachment_window(&mut self, ctx: &egui::Context) {
        if self.attaching.is_none() {
            return;
        }
        let (mut go, mut close) = (false, false);
        egui::Window::new(t!(
            "Attach the vault's first file?",
            "Allegare il primo file dell'archivio?"
        ))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.label(t!(
                "The file goes inside the vault, encrypted with the rest: backups and copies have it too.",
                "Il file va dentro l'archivio, cifrato con il resto: lo hanno anche i backup e le copie."
            ));
            ui.add_space(6.0);
            ui.label(t!(
                "Once it is in, versions of Scrigno without attached files cannot open the vault: first update every \
                     computer that shares it.",
                "Una volta aggiunto, le versioni di Scrigno senza file allegati non potranno aprire l'archivio: prima \
                     aggiorna tutti i computer che lo condividono."
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                go = primary_button(ui, t!("Attach", "Allega")).clicked();
                close = tonal_button(ui, None, t!("Cancel", "Annulla")).clicked();
            });
        });
        if close {
            self.attaching = None;
        } else if go && let Some(waiting) = self.attaching.take() {
            self.attach_now(waiting);
        }
    }
}
