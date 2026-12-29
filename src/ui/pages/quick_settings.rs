//! The "quick search" card of the settings page.

use super::{setting_row, settings_card};
use crate::hotkey::{Key, Keys};
use crate::ui::quick::Quick;
use crate::ui::theme::{danger, ink, muted, semibold};
use crate::ui::widgets::{check_box, tonal_button};
use eframe::egui::{self, RichText};

/// Draws the card; whether the choice changed and has to be saved.
pub(super) fn quick_card(ui: &mut egui::Ui, quick: &mut Quick) -> bool {
    let mut changed = false;
    settings_card(ui, t!("Quick search", "Ricerca rapida"), |ui| {
        let label = t!(
            "Open a small search from any program with a shortcut",
            "Apri una piccola ricerca da qualsiasi programma con una scorciatoia"
        );
        if check_box(ui, &mut quick.choice.on, label).changed() {
            quick.picking = false;
            quick.apply(ui.ctx());
            changed = true;
        }
        if quick.choice.on {
            changed |= shortcut_row(ui, quick);
        }
        if let Some(problem) = &quick.problem {
            ui.label(RichText::new(problem).size(12.5).color(danger()));
        }
        let about = t!(
            "Search, press Enter to copy, and paste where you were. Scrigno has to be running. The system tells it only when \
             this shortcut is pressed: it does not see your other keys.",
            "Cerca, premi Invio per copiare e incolla dov'eri. Scrigno deve essere aperto. Il sistema lo avvisa solo quando \
             premi questa scorciatoia: gli altri tasti non li vede."
        );
        ui.label(RichText::new(about).size(12.0).color(muted()));
    });
    changed
}

fn shortcut_row(ui: &mut egui::Ui, quick: &mut Quick) -> bool {
    let mut changed = false;
    setting_row(ui, t!("Shortcut", "Scorciatoia"), |ui| {
        if !quick.picking {
            ui.label(RichText::new(quick.choice.keys.label()).family(semibold()).color(ink()));
            if tonal_button(ui, None, t!("Change", "Cambia")).clicked() {
                quick.picking = true;
                quick.apply(ui.ctx());
            }
            return;
        }
        let ask = t!(
            "Press the new shortcut, with two modifier keys…",
            "Premi la nuova scorciatoia, con due tasti modificatori…"
        );
        ui.label(RichText::new(ask).color(ink()));
        let cancelled = tonal_button(ui, None, t!("Cancel", "Annulla")).clicked()
            || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let picked = ui.input(|i| i.events.iter().find_map(picked));
        if let Some(keys) = picked {
            quick.choice.keys = keys;
            changed = true;
        }
        if cancelled || changed {
            quick.picking = false;
            quick.apply(ui.ctx());
        }
    });
    changed
}

/// The combination a key press makes, if it may be the shortcut.
fn picked(event: &egui::Event) -> Option<Keys> {
    let egui::Event::Key {
        key,
        physical_key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    // macOS knows a key by its place and Windows by its letter: on a keyboard where they differ the shortcut shown would
    // not be the one that works, so such a key cannot be chosen
    let (named, placed) = (from_egui(*key), physical_key.and_then(from_egui));
    let key = match (named, placed) {
        (Some(named), Some(placed)) if named != placed => return None,
        // a digit pressed with Shift is named by its sign
        (named, placed) => named.or(placed)?,
    };
    let keys = Keys {
        control: modifiers.ctrl,
        alt: modifiers.alt,
        shift: modifiers.shift,
        command: modifiers.mac_cmd,
        key,
    };
    keys.usable().then_some(keys)
}

fn from_egui(key: egui::Key) -> Option<Key> {
    if key == egui::Key::Space {
        return Some(Key::Space);
    }
    let name = key.name();
    let mut chars = name.chars();
    match (chars.next()?, chars.as_str()) {
        (c, "") if c.is_ascii_uppercase() || c.is_ascii_digit() => Some(Key::Char(c)),
        ('F', number) => number.parse().ok().filter(|n| (1..=12).contains(n)).map(Key::Function),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Modifiers;

    fn pressed(key: egui::Key, physical_key: Option<egui::Key>, modifiers: Modifiers) -> Option<Keys> {
        picked(&egui::Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat: false,
            modifiers,
        })
    }

    #[test]
    fn a_pressed_combination_becomes_the_shortcut() {
        let held = Modifiers::ALT | Modifiers::SHIFT;
        let text = |keys: Option<Keys>| keys.map(Keys::text);
        let at = |key| Some(key);
        assert_eq!(
            text(pressed(egui::Key::Space, at(egui::Key::Space), held)).as_deref(),
            Some("alt+shift+space")
        );
        assert_eq!(text(pressed(egui::Key::K, None, held)).as_deref(), Some("alt+shift+k"));
        assert_eq!(
            text(pressed(egui::Key::F5, at(egui::Key::F5), held)).as_deref(),
            Some("alt+shift+f5")
        );
        let digit = pressed(egui::Key::Exclamationmark, at(egui::Key::Num1), held);
        assert_eq!(text(digit).as_deref(), Some("alt+shift+1"));
        assert_eq!(pressed(egui::Key::K, None, Modifiers::ALT), None, "one modifier");
        assert_eq!(pressed(egui::Key::Tab, None, held), None);
        assert_eq!(
            pressed(egui::Key::A, at(egui::Key::Q), held),
            None,
            "a keyboard with other places"
        );
    }
}
