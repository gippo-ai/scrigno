//! Shown instead of the lock screen when the vault was written by a later version of Scrigno. This one cannot open it,
//! so asking for the password, or for a Secret Key that seems forgotten, would only mislead.

use crate::ui::App;
use crate::ui::theme::{danger, good, ink, muted, semibold};
use crate::ui::updates::Phase;
use crate::ui::widgets::{primary_button_full, text_button};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn newer_vault_screen(&mut self, ui: &mut egui::Ui) {
        let brand = self.brand;
        let blocked = self.modal_open() || self.updates.window;
        let (mut check, mut restore) = (false, false);
        let ctx = ui.ctx().clone();
        let updates = &self.updates;
        Self::centered_card(ui, &brand, 420.0, |ui| {
            if blocked {
                ui.disable();
            }
            ui.label(
                RichText::new(t!("Update Scrigno", "Aggiorna Scrigno"))
                    .size(26.0)
                    .family(semibold())
                    .color(ink()),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(t!(
                    "This vault was written by a newer version of Scrigno, for example on another computer that shares \
                     it. This version cannot open it. Your data has not been touched.",
                    "Questo archivio è stato scritto da una versione più recente di Scrigno, per esempio su un altro \
                     computer che lo condivide. Questa versione non può aprirlo. I tuoi dati non sono stati toccati."
                ))
                .color(muted()),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(tf!(
                    "You have version {}.",
                    "Hai la versione {}.",
                    env!("CARGO_PKG_VERSION")
                ))
                .size(13.0)
                .color(muted()),
            );
            ui.add_space(16.0);
            let manual = updates.manual();
            updates.with(|phase| match phase {
                Phase::Checking | Phase::Downloading { .. } => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(t!("Checking…", "Controllo in corso…")).color(muted()));
                    });
                }
                other => {
                    check =
                        primary_button_full(ui, t!("Look for the new version", "Cerca la nuova versione")).clicked();
                    let (text, color) = match other {
                        Phase::UpToDate if manual => (
                            t!(
                                "There is no newer version yet.",
                                "Non c'è ancora una versione più recente."
                            )
                            .to_string(),
                            good(),
                        ),
                        Phase::Failed(why) if manual => (crate::textsafe::short(why, 300), danger()),
                        _ => return,
                    };
                    ui.add_space(6.0);
                    ui.label(RichText::new(text).color(color));
                }
            });
            ui.add_space(6.0);
            ui.separator();
            restore = text_button(ui, t!("Restore from backup", "Ripristina da backup")).clicked();
            Self::language_footer(ui);
        });
        if blocked {
            return;
        }
        if check {
            self.updates.check(&ctx, true);
        }
        if restore {
            self.open_restore();
        }
    }
}
