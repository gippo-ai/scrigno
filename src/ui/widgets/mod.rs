//! Drawing helpers shared by screens, pages and windows.
//!
//! - `buttons`: primary, tonal, danger and icon buttons, status pills
//! - `cards`: the frosted card and panel, the white group, the row-card, the item tile, the strength bar
//! - `fields`: the search field, the checkbox, the drop-down
//! - `score`: the security score ring
//! - `well`: the recessed area with rings and its raised chip

use eframe::egui;

mod buttons;
mod cards;
mod fields;
mod score;
mod well;

pub(super) use buttons::{
    Tone, chip_button, danger_button, focus_color, icon_button, icon_button_tinted, pill, primary_button,
    primary_button_full, primary_icon_button, primary_icon_button_full, segmented, text_button, tonal_button,
};
pub(super) use cards::{
    CARD_RADIUS, PANEL_RADIUS, ROW_RADIUS, RowState, card_frame, group_frame, item_icon, paint_card,
    paint_category_tile, paint_icon, paint_row_card, panel_frame, strength_bar,
};
pub(super) use fields::{check_box, combo_box, language_combo, radio_row, search_field};
pub(super) use score::{paint_score_ring, score_tone};
pub(super) use well::{paint_chip, paint_tinted_chip, paint_well, paint_well_icon};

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
        let enter = crate::i18n::pick(lang, "Enter", "Invio");
        mac.replace('⌘', "Ctrl+")
            .replace('⇧', shift)
            .replace('⌥', "Alt+")
            .replace('↵', enter)
    }
}

pub(super) fn masked(s: &str) -> String {
    "•".repeat(s.chars().count().clamp(8, 16))
}

/// How long a decision window must be on screen, in front and untouched, before its buttons work. One second is what
/// browsers wait before an install or permission dialog accepts a click (Firefox's `security.dialog_enable_delay`).
const PROMPT_DELAY: std::time::Duration = std::time::Duration::from_millis(1000);

/// The wait of the prompt on screen: which request it is, and since when it has been in front and untouched (`None`
/// while the window is behind: the wait starts when it is next in front).
pub(super) type PromptClock = Option<(String, Option<std::time::Instant>)>;

fn behind(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().focused == Some(false) || i.viewport().visible() == Some(false))
}

/// Called from `App::logic`, which runs even while the window is covered or minimised and eframe draws nothing: a
/// prompt that was armed must not still be armed when the window comes back.
pub(super) fn prompt_unseen(clock: &mut PromptClock, ctx: &egui::Context) {
    if let Some((_, at)) = clock
        && behind(ctx)
    {
        *at = None;
    }
}

/// Whether the prompt identified by `key` may be answered now. Scrigno brings its window forward when something asks,
/// so a prompt can appear under a click or a keystroke meant for another program. Until it is armed its buttons ignore
/// input, and the wait starts over:
/// - for a different `key` (a new request: the key must differ for every request, even an identical one), which also
///   takes the keyboard focus away from whatever had it, so Enter or Space cannot answer it;
/// - when the window comes back in front, even if it was armed before (the click that brings it back is not an
///   answer; see `prompt_unseen` for the time it is not drawn at all);
/// - while a mouse button or a key is held down before it is armed (input that began before the prompt could be read).
///   Once armed, pressing is how the person answers, so it no longer starts the wait over.
pub(super) fn prompt_armed(clock: &mut PromptClock, key: &str, ctx: &egui::Context) -> bool {
    let new = !matches!(clock, Some((k, _)) if k == key);
    if new && let Some(id) = ctx.memory(|m| m.focused()) {
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
    let held = ctx.input(|i| i.pointer.any_down() || !i.keys_down.is_empty());
    let now = std::time::Instant::now();
    let shown = (!behind(ctx)).then_some(now);
    match clock {
        Some((k, at)) if k == key => match at {
            None => *at = shown,
            Some(_) if shown.is_none() => *at = None,
            Some(t) if held && t.elapsed() < PROMPT_DELAY => *t = now,
            Some(_) => {}
        },
        _ => *clock = Some((key.to_string(), shown)),
    }
    let armed = clock
        .as_ref()
        .and_then(|(_, at)| *at)
        .is_some_and(|at| at.elapsed() >= PROMPT_DELAY);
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
        assert_eq!(shortcut_for("⌥↵", false, Lang::It), "Alt+Invio");
    }

    /// One pass of `ctx` with `input`, asking whether the prompt `key` is armed.
    fn armed_after(ctx: &egui::Context, since: &mut PromptClock, key: &str, input: egui::RawInput) -> bool {
        let mut armed = false;
        let mut output = ctx.run_ui(input, |ui| armed = prompt_armed(since, key, ui.ctx()));
        output.textures_delta.clear();
        armed
    }

    fn waited(since: &mut PromptClock) {
        *since.as_mut().unwrap().1.as_mut().expect("in front") -= std::time::Duration::from_secs(2);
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
        // part of the wait passing while something is held down
        let partly = |since: &mut PromptClock| {
            *since.as_mut().unwrap().1.as_mut().expect("in front") -= PROMPT_DELAY * 6 / 10;
        };
        armed_after(&ctx, &mut since, "r", front.clone());
        waited(&mut since);
        assert!(
            !armed_after(&ctx, &mut since, "r", behind),
            "not in front: a click there was meant elsewhere"
        );
        let mut pressed = front.clone();
        pressed.events.push(egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        });
        armed_after(&ctx, &mut since, "r", pressed);
        partly(&mut since);
        armed_after(&ctx, &mut since, "r", front.clone());
        partly(&mut since);
        assert!(
            !armed_after(&ctx, &mut since, "r", front.clone()),
            "a press that began before it was armed holds it off for as long as it is held"
        );
        let mut released = front.clone();
        released.events.push(egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        });
        armed_after(&ctx, &mut since, "r", released);
        let mut key = front.clone();
        key.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        armed_after(&ctx, &mut since, "r", key);
        partly(&mut since);
        armed_after(&ctx, &mut since, "r", front.clone());
        partly(&mut since);
        assert!(!armed_after(&ctx, &mut since, "r", front.clone()), "a key held down");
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

    /// What one pass of a prompt with an Allow button reports: (armed, Allow was clicked).
    fn prompt_frame(ctx: &egui::Context, since: &mut PromptClock, input: egui::RawInput) -> (bool, bool) {
        let (mut armed, mut clicked) = (false, false);
        let mut output = ctx.run_ui(input, |ui| {
            armed = prompt_armed(since, "r", ui.ctx());
            ui.add_enabled_ui(armed, |ui| clicked = ui.button("Allow").clicked());
        });
        output.textures_delta.clear();
        (armed, clicked)
    }

    #[test]
    fn an_armed_prompt_answers_a_real_click_and_disarms_when_the_window_goes_behind() {
        let ctx = egui::Context::default();
        let mut since = None;
        let at = |focused: bool, event: Option<egui::Event>| {
            let mut input = egui::RawInput::default();
            input.viewports.entry(input.viewport_id).or_default().focused = Some(focused);
            input.events.extend(event);
            input
        };
        let button = |pressed| {
            Some(egui::Event::PointerButton {
                pos: egui::pos2(20.0, 15.0),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            })
        };
        let hover = Some(egui::Event::PointerMoved(egui::pos2(20.0, 15.0)));
        prompt_frame(&ctx, &mut since, at(true, None));
        waited(&mut since);
        assert!(prompt_frame(&ctx, &mut since, at(true, hover.clone())).0);
        // a click is a press in one frame and a release in a later one: pressing must not disarm what it is clicking
        assert!(prompt_frame(&ctx, &mut since, at(true, button(true))).0);
        assert!(
            prompt_frame(&ctx, &mut since, at(true, button(false))).1,
            "the person's click goes through"
        );
        // once the window has gone behind, coming back starts the wait over
        prompt_frame(&ctx, &mut since, at(false, None));
        assert!(!prompt_frame(&ctx, &mut since, at(true, hover)).0);
        prompt_frame(&ctx, &mut since, at(true, button(true)));
        assert!(
            !prompt_frame(&ctx, &mut since, at(true, button(false))).1,
            "the click that brought the window back does not answer"
        );
        // covered by another window, it is not drawn at all: only `logic` runs, and must stop the wait too
        prompt_frame(&ctx, &mut since, at(true, None));
        waited(&mut since);
        assert!(prompt_frame(&ctx, &mut since, at(true, None)).0);
        let mut covered = egui::RawInput::default();
        let info = covered.viewports.entry(covered.viewport_id).or_default();
        (info.focused, info.minimized, info.occluded) = (Some(false), Some(false), Some(true));
        let _ = ctx.run_logic(&covered, |ctx| prompt_unseen(&mut since, ctx));
        prompt_frame(&ctx, &mut since, at(true, button(true)));
        assert!(
            !prompt_frame(&ctx, &mut since, at(true, button(false))).1,
            "back from under another window, the first click does not answer"
        );
    }

    #[test]
    fn a_new_prompt_takes_the_keyboard_focus_away() {
        let ctx = egui::Context::default();
        let mut since = None;
        // the Allow button of the prompt on screen, focused by keyboard (Tab) by the person
        let frame = |since: &mut PromptClock, key: &str, focus: bool| {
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
