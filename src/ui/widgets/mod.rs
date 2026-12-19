//! Drawing helpers shared by screens, pages and windows.
//!
//! - `buttons`: primary, tonal, danger and icon buttons, status pills
//! - `cards`: card, glass and panel frames, the item tile, the strength bar
//! - `fields`: the search field
//! - `score`: the security score ring

use eframe::egui;

mod buttons;
mod cards;
mod fields;
mod score;

pub(super) use buttons::{
    Tone, danger_button, focus_color, icon_button, icon_button_badged, icon_button_tinted, pill, primary_button,
    primary_button_full, primary_icon_button, primary_icon_button_full, segmented, text_button, tonal_button,
};
pub(super) use cards::{
    CARD_RADIUS, PANEL_RADIUS, card_frame, glass_frame, group_frame, item_icon, paint_category_tile, paint_hero_tile,
    paint_icon, panel_frame, strength_bar,
};
pub(super) use fields::{check_box, combo_box, language_combo, search_field};
pub(super) use score::{paint_score_ring, score_tone};

/// A shortcut written the macOS way ("⌘⇧L") as this platform names it: unchanged on macOS, "Ctrl+Shift+L" elsewhere
/// ("Ctrl+Maiusc+L" in Italian; egui's `command` modifier is Cmd on macOS and Ctrl on Linux and Windows).
pub(super) fn shortcut(mac: &str) -> String {
    shortcut_for(mac, cfg!(target_os = "macos"), crate::i18n::lang())
}

fn shortcut_for(mac: &str, on_mac: bool, lang: crate::i18n::Lang) -> String {
    if on_mac {
        mac.to_string()
    } else {
        let shift = crate::i18n::pick(lang, "Shift+", "Maiusc+");
        mac.replace('⌘', "Ctrl+").replace('⇧', shift)
    }
}

pub(super) fn masked(s: &str) -> String {
    "•".repeat(s.chars().count().clamp(8, 16))
}

/// How long a decision window must be on screen, in front and untouched, before its buttons work. One second is what
/// browsers wait before an install or permission dialog accepts a click (Firefox's `security.dialog_enable_delay`).
const PROMPT_DELAY: std::time::Duration = std::time::Duration::from_millis(1000);

/// Whether the prompt identified by `key` may be answered now. Scrigno brings its window forward when something asks,
/// so a prompt can appear under a click or a keystroke meant for another program. Until it is armed its buttons ignore
/// input, and the wait starts over:
/// - for a different `key` (a new request: the key must differ for every request, even an identical one), which also
///   takes the keyboard focus away from whatever had it, so Enter or Space cannot answer it;
/// - while the window is not the one in front, or a mouse button or a key is held down (input that began before the
///   prompt could be read).
pub(super) fn prompt_armed(since: &mut Option<(String, std::time::Instant)>, key: &str, ctx: &egui::Context) -> bool {
    let new = !matches!(since, Some((k, _)) if k == key);
    if new && let Some(id) = ctx.memory(|m| m.focused()) {
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
    let busy = ctx.input(|i| i.viewport().focused == Some(false) || i.pointer.any_down() || !i.keys_down.is_empty());
    let now = std::time::Instant::now();
    match since {
        Some((k, at)) if k == key => {
            if busy {
                *at = now;
            }
        }
        _ => *since = Some((key.to_string(), now)),
    }
    let armed = since.as_ref().is_some_and(|(_, at)| at.elapsed() >= PROMPT_DELAY);
    if !armed {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    armed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_name_the_command_key_of_the_platform() {
        use crate::i18n::Lang;
        let s = shortcut("⌘⇧L lock · ⌘F search");
        if cfg!(target_os = "macos") {
            assert_eq!(s, "⌘⇧L lock · ⌘F search");
        } else {
            assert_eq!(s, "Ctrl+Shift+L lock · Ctrl+F search");
        }
        assert_eq!(shortcut_for("⌘⇧L", true, Lang::It), "⌘⇧L");
        assert_eq!(shortcut_for("⌘⇧L", false, Lang::En), "Ctrl+Shift+L");
        assert_eq!(shortcut_for("⌘⇧L", false, Lang::It), "Ctrl+Maiusc+L");
    }

    /// One pass of `ctx` with `input`, asking whether the prompt `key` is armed.
    fn armed_after(
        ctx: &egui::Context,
        since: &mut Option<(String, std::time::Instant)>,
        key: &str,
        input: egui::RawInput,
    ) -> bool {
        let mut armed = false;
        let mut output = ctx.run_ui(input, |ui| armed = prompt_armed(since, key, ui.ctx()));
        output.textures_delta.clear();
        armed
    }

    fn waited(since: &mut Option<(String, std::time::Instant)>) {
        since.as_mut().unwrap().1 -= std::time::Duration::from_secs(2);
    }

    #[test]
    fn a_prompt_is_not_armed_until_it_has_been_showing_for_a_while_and_a_new_one_starts_over() {
        let ctx = egui::Context::default();
        let mut since = None;
        assert!(
            !armed_after(&ctx, &mut since, "richiesta-1", Default::default()),
            "just appeared"
        );
        waited(&mut since);
        assert!(armed_after(&ctx, &mut since, "richiesta-1", Default::default()));
        // a different request replaces it: the wait begins again
        assert!(!armed_after(&ctx, &mut since, "richiesta-2", Default::default()));
    }

    #[test]
    fn a_prompt_waits_while_the_window_is_behind_or_input_is_held_down() {
        let ctx = egui::Context::default();
        let mut since = None;
        let behind = {
            let mut input = egui::RawInput::default();
            input.viewports.entry(input.viewport_id).or_default().focused = Some(false);
            input
        };
        let front = {
            let mut input = egui::RawInput::default();
            input.viewports.entry(input.viewport_id).or_default().focused = Some(true);
            input
        };
        armed_after(&ctx, &mut since, "r", front.clone());
        waited(&mut since);
        assert!(
            !armed_after(&ctx, &mut since, "r", behind),
            "not in front: a click there was meant elsewhere"
        );
        waited(&mut since);
        let mut pressed = front.clone();
        pressed.events.push(egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        });
        assert!(
            !armed_after(&ctx, &mut since, "r", pressed),
            "a press that began before must not count"
        );
        waited(&mut since);
        let mut released = front.clone();
        released.events.push(egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        });
        armed_after(&ctx, &mut since, "r", released);
        waited(&mut since);
        let mut key = front.clone();
        key.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        assert!(!armed_after(&ctx, &mut since, "r", key), "a key held down");
        let mut key_up = front.clone();
        key_up.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        });
        armed_after(&ctx, &mut since, "r", key_up);
        waited(&mut since);
        assert!(
            armed_after(&ctx, &mut since, "r", front),
            "in front and untouched for long enough"
        );
    }

    #[test]
    fn a_new_prompt_takes_the_keyboard_focus_away() {
        let ctx = egui::Context::default();
        let mut since = None;
        // the Allow button of the prompt on screen, focused by keyboard (Tab) by the person
        let frame = |since: &mut Option<(String, std::time::Instant)>, key: &str, focus: bool| {
            let mut id = None;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                prompt_armed(since, key, ui.ctx());
                let button = ui.button("Allow");
                if focus {
                    button.request_focus();
                }
                id = Some(button.id);
            });
            output.textures_delta.clear();
            id.unwrap()
        };
        let allow = frame(&mut since, "first", true);
        frame(&mut since, "first", false);
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(allow),
            "the same prompt keeps its focus"
        );
        frame(&mut since, "second", false);
        assert_eq!(
            ctx.memory(|m| m.focused()),
            None,
            "Enter or Space must not answer the next prompt"
        );
    }
}
