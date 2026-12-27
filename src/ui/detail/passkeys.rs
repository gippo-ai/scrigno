//! The passkeys of a login: which site and account each one is for. The key itself is never shown.

use super::field_row::{field_group, labelled_row};
use crate::time::fmt_time;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::state::Doomed;
use crate::ui::theme::{ink, muted};
use crate::ui::widgets::icon_button;
use crate::vault::Item;
use eframe::egui::{self, RichText};

impl App {
    pub(super) fn passkey_rows(&mut self, ui: &mut egui::Ui, item: &Item) {
        if item.passkeys.is_empty() {
            return;
        }
        ui.add_space(12.0);
        field_group(ui, |ui| {
            for p in &item.passkeys {
                labelled_row(
                    ui,
                    "Passkey",
                    38.0,
                    |ui| {
                        ui.add(egui::Label::new(RichText::new(&p.rp_id).color(ink())).wrap());
                        let mut about = tf!("Created {}", "Creata {}", fmt_time(p.created));
                        if !p.account().is_empty() {
                            about = format!("{}  ·  {about}", p.account());
                        }
                        if p.replaced {
                            about += t!("  ·  replaced by a newer one", "  ·  sostituita da una più recente");
                        }
                        ui.add(egui::Label::new(RichText::new(about).size(12.0).color(muted())).wrap());
                    },
                    |ui| {
                        if icon_button(ui, Icon::Trash, t!("Delete the passkey", "Elimina la passkey")).clicked() {
                            self.confirm_delete = Some(Doomed::Passkey {
                                item: item.id.clone(),
                                id: p.id.clone(),
                            });
                        }
                    },
                );
            }
        });
    }
}
