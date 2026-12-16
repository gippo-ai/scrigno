//! The "recovery" card of the settings page: where the Secret Key can come back from if it is lost.

use super::settings_card;
use crate::time::fmt_time;
use crate::ui::theme::{good, ink, muted, warn};
use crate::vault::RecoveryInfo;
use eframe::egui::{self, RichText};

/// What the person chose on the card.
pub(super) enum Choice {
    None,
    MakeShares,
    Rotate,
}

pub(super) fn recovery_card(ui: &mut egui::Ui, info: Option<&RecoveryInfo>) -> Choice {
    let mut choice = Choice::None;
    settings_card(ui, t!("Account recovery", "Recupero dell'account"), |ui| {
        ui.label(
            RichText::new(t!(
                "If you lose the Emergency Kit and the Secret Key is no longer on any device, the vault does not open. \
                 Recovery shares split the Secret Key among people or places you trust: a few of them are needed, and \
                 the master password too. A forgotten master password still cannot be recovered.",
                "Se perdi il Kit di emergenza e la Secret Key non è più su nessun dispositivo, l'archivio non si apre. \
                 Le quote di recupero dividono la Secret Key tra persone o luoghi di fiducia: ne servono alcune, e comunque \
                 la password principale. Dimenticare la password principale resta irrecuperabile."
            ))
            .size(12.0)
            .color(muted()),
        );
        match info {
            Some(i) => ui.label(
                RichText::new(tf!(
                    "Shares made on {}: {} of {} needed (set {})",
                    "Quote create il {}: servono {} su {} (insieme {})",
                    fmt_time(i.created),
                    i.threshold,
                    i.total,
                    i.set
                ))
                .color(good()),
            ),
            None => {
                ui.label(RichText::new(t!("No recovery shares made", "Nessuna quota di recupero creata")).color(warn()))
            }
        };
        ui.horizontal(|ui| {
            if ui
                .button(if info.is_some() {
                    t!("Make new shares…", "Crea nuove quote…")
                } else {
                    t!("Make recovery shares…", "Crea quote di recupero…")
                })
                .clicked()
            {
                choice = Choice::MakeShares;
            }
            if ui
                .button(t!("Rotate the Secret Key…", "Ruota la Secret Key…"))
                .clicked()
            {
                choice = Choice::Rotate;
            }
        });
        ui.label(
            RichText::new(t!(
                "Rotating the Secret Key makes the old Kit and every share already given useless.",
                "Ruotare la Secret Key rende inutili il vecchio Kit e tutte le quote già date."
            ))
            .size(12.0)
            .color(ink()),
        );
    });
    choice
}
