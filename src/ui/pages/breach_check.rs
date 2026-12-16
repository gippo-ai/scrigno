//! The offline breach check card on the Security page: the path of the list and the button that runs the check.

use crate::ui::icons::Icon;
use crate::ui::theme::{danger, good, ink, muted, pal, semibold};
use crate::ui::widgets::{glass_frame, tonal_button};
use eframe::egui::{self, RichText};

/// What the offline breach check card asks the page to do.
#[derive(Default)]
pub(super) struct BreachAction {
    /// The path as typed so far (kept in memory; saved when the field loses focus or a check starts).
    pub path: Option<String>,
    pub save: bool,
    pub run: bool,
}

pub(super) fn breach_card(
    ui: &mut egui::Ui,
    path: &mut String,
    running: bool,
    state: Option<&(bool, String)>,
) -> BreachAction {
    let mut act = BreachAction::default();
    glass_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            Icon::ShieldCheck.show(ui, 20.0, pal().accent_text);
            let title = RichText::new(t!("Breach check, offline", "Controllo delle violazioni, senza rete"));
            ui.label(title.size(16.0).family(semibold()).color(ink()));
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!(
                "Scrigno connects to nothing: it compares the SHA-1 fingerprint of each password with a list you \
                 download yourself (“Pwned Passwords”, the SHA-1 version ordered by hash, from the Have I Been Pwned \
                 site), reading it straight from the file without loading it into memory. The fingerprints stay in \
                 memory and are not saved.",
                "Scrigno non si collega a nulla: confronta l'impronta SHA-1 di ogni password con un elenco che \
                 scarichi tu («Pwned Passwords», la versione SHA-1 ordinata per hash, dal sito di Have I Been Pwned), \
                 leggendolo direttamente dal file senza caricarlo in memoria. Le impronte restano in memoria e non \
                 vengono salvate."
            ))
            .size(13.0)
            .color(muted()),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(path)
                .hint_text(t!("Path of the list file", "Percorso del file dell'elenco"))
                .desired_width((ui.available_width() - 190.0).max(160.0));
            let r = ui.add(field);
            let dirty = r.id.with("dirty");
            if r.changed() {
                act.path = Some(path.clone());
                ui.data_mut(|d| d.insert_temp(dirty, true));
            }
            if r.lost_focus() && ui.data_mut(|d| d.remove_temp::<bool>(dirty)).unwrap_or(false) {
                act.save = true;
            }
            ui.add_enabled_ui(!running && !path.trim().is_empty(), |ui| {
                if tonal_button(ui, Some(Icon::Refresh), t!("Check now", "Controlla ora")).clicked() {
                    act.run = true;
                }
            });
            if running {
                ui.spinner();
            }
        });
        if let Some((ok, msg)) = state {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let c = if *ok { good() } else { danger() };
                (if *ok { Icon::CircleCheck } else { Icon::CircleAlert }).show(ui, 16.0, c);
                ui.label(RichText::new(msg).color(c));
            });
        }
    });
    act
}
