//! The "merge another copy" card of the settings.

use super::settings_card;
use crate::ui::merge::MergeUi;
use crate::ui::theme::{danger, good, muted};
use crate::ui::widgets::tonal_button;
use eframe::egui::{self, RichText};

/// Whether the person asked to read the file.
pub(super) fn merge_card(ui: &mut egui::Ui, state: &mut MergeUi) -> bool {
    let mut read = false;
    settings_card(
        ui,
        t!(
            "Merge another copy of this vault",
            "Unisci un'altra copia di questo archivio"
        ),
        |ui| {
            ui.label(
            RichText::new(t!(
                "For a vault used on two computers: when both copies were changed, this brings the changes of the other one \
                 here. It works with any copy made since the master password and the Secret Key last changed, such as the \
                 “conflicted copy” a sync service leaves. You see what would happen first.",
                "Per un archivio usato su due computer: quando sono state modificate entrambe le copie, porta qui le modifiche \
                 dell'altra. Funziona con qualsiasi copia fatta dopo l'ultimo cambio della password principale o della Secret \
                 Key, come la «copia in conflitto» lasciata da un servizio di sincronizzazione. Prima vedi cosa succederebbe."
            ))
            .size(12.0)
            .color(muted()),
        );
            ui.horizontal(|ui| {
                let typed = ui.add(
                    egui::TextEdit::singleline(&mut state.path)
                        .hint_text(t!(
                            "path of the other vault file",
                            "percorso dell'altro file dell'archivio"
                        ))
                        .desired_width(320.0),
                );
                let enter = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = !state.path.trim().is_empty();
                let press = ui.add_enabled_ui(ready, |ui| tonal_button(ui, None, t!("Compare", "Confronta")));
                read = ready && (enter || press.inner.clicked());
            });
            if let Some((ok, m)) = &state.message {
                ui.label(RichText::new(m).color(if *ok { good() } else { danger() }));
            }
        },
    );
    read
}
