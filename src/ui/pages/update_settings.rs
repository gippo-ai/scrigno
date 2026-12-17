//! The "updates" card of the settings page.

use super::{setting_row, settings_card};
use crate::time::fmt_time;
use crate::ui::theme::{danger, good, ink, muted};
use crate::ui::updates::{Phase, Updates};
use crate::ui::widgets::{check_box, primary_button, tonal_button};
use eframe::egui::{self, RichText};

/// What the person chose on the card.
pub(super) enum Choice {
    None,
    CheckNow,
    Show,
    Restart,
    /// The daily check was turned on or off.
    Auto,
}

pub(super) fn update_card(ui: &mut egui::Ui, updates: &mut Updates) -> Choice {
    let mut choice = Choice::None;
    settings_card(ui, t!("Updates", "Aggiornamenti"), |ui| {
        setting_row(ui, t!("This version", "Questa versione"), |ui| {
            ui.label(RichText::new(format!("Scrigno {}", env!("CARGO_PKG_VERSION"))).color(ink()));
        });
        if check_box(
            ui,
            &mut updates.auto,
            t!(
                "Check for a new version once a day",
                "Cerca una nuova versione una volta al giorno"
            ),
        )
        .changed()
        {
            choice = Choice::Auto;
        }
        ui.label(
            RichText::new(t!(
                "Off unless you turn it on: Scrigno connects to nothing by itself. A check asks GitHub for the latest \
                 release and sends only this program's version. A new version is installed only when you choose to, \
                 and only if it carries the signature of Scrigno's release key.",
                "Spento finché non lo attivi: Scrigno non si collega a nulla da solo. Un controllo chiede a GitHub \
                 l'ultima release e invia solo la versione di questo programma. Una nuova versione si installa solo \
                 quando lo scegli, e solo se porta la firma della chiave delle release di Scrigno."
            ))
            .size(12.0)
            .color(muted()),
        );
        ui.add_space(6.0);
        let manual = updates.manual();
        let last = updates.last_check;
        updates.with(|phase| {
            ui.horizontal(|ui| match phase {
                Phase::Checking => {
                    ui.spinner();
                    ui.label(RichText::new(t!("Checking…", "Controllo in corso…")).color(muted()));
                }
                Phase::Downloading { .. } => {
                    ui.spinner();
                    ui.label(
                        RichText::new(t!("Downloading the update…", "Download dell'aggiornamento…")).color(muted()),
                    );
                }
                Phase::Installed(_) => {
                    ui.label(
                        RichText::new(t!(
                            "Update installed: restart Scrigno to use it.",
                            "Aggiornamento installato: riavvia Scrigno per usarlo."
                        ))
                        .color(good()),
                    );
                    if primary_button(ui, t!("Restart now", "Riavvia ora")).clicked() {
                        choice = Choice::Restart;
                    }
                }
                Phase::Available(r) => {
                    if primary_button(ui, &tf!("Show version {}", "Mostra la versione {}", r.version)).clicked() {
                        choice = Choice::Show;
                    }
                }
                other => {
                    if tonal_button(ui, None, t!("Check now", "Controlla ora")).clicked() {
                        choice = Choice::CheckNow;
                    }
                    match other {
                        Phase::UpToDate if manual => {
                            ui.label(
                                RichText::new(t!("This is the latest version.", "È l'ultima versione.")).color(good()),
                            );
                        }
                        Phase::Failed(why) if manual => {
                            ui.label(RichText::new(crate::textsafe::short(why, 300)).color(danger()));
                        }
                        _ => {
                            if let Some(t) = last {
                                let when = tf!("Last checked {}", "Ultimo controllo {}", fmt_time(t));
                                ui.label(RichText::new(when).size(12.0).color(muted()));
                            }
                        }
                    }
                }
            });
        });
    });
    choice
}
