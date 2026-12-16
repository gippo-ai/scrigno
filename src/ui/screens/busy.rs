//! Shown instead of the vault when another Scrigno already has this data directory.

use crate::ui::App;
use crate::ui::theme::{ink, muted, semibold};
use crate::ui::widgets::primary_button_full;
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn busy_screen(&mut self, ui: &mut egui::Ui) {
        let brand = self.brand.clone();
        let mut quit = false;
        Self::centered_card(ui, &brand, 420.0, |ui| {
            ui.vertical_centered(|ui| {
                Self::logo(ui, &brand);
                ui.add_space(12.0);
                ui.label(
                    RichText::new(t!("Scrigno is already open", "Scrigno è già aperto"))
                        .size(26.0)
                        .family(semibold())
                        .color(ink()),
                );
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(t!(
                    "Another window or program is using this same data. Two copies open at once would overwrite each \
                     other and changes would be lost: close the other one and reopen Scrigno.",
                    "Un'altra finestra o un altro programma sta usando questi stessi dati. Due copie aperte insieme si \
                     sovrascriverebbero a vicenda e le modifiche andrebbero perse: chiudi l'altra e riapri Scrigno.",
                ))
                .color(muted()),
            );
            ui.add_space(14.0);
            if primary_button_full(ui, t!("Close", "Chiudi")).clicked() {
                quit = true;
            }
        });
        if quit {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
