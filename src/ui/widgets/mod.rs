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

/// How long a decision window must be on screen before its buttons work.
const PROMPT_DELAY: std::time::Duration = std::time::Duration::from_millis(600);

/// Whether the prompt identified by `key` has been showing long enough to be answered. A prompt that appears while a
/// person is clicking could otherwise take that click as "Autorizza"; until it is armed the buttons ignore clicks, and a
/// different `key` (a new request) starts the wait again.
pub(super) fn prompt_armed(since: &mut Option<(String, std::time::Instant)>, key: &str, ctx: &egui::Context) -> bool {
    let started = match since {
        Some((k, at)) if k == key => *at,
        _ => {
            let now = std::time::Instant::now();
            *since = Some((key.to_string(), now));
            now
        }
    };
    if started.elapsed() >= PROMPT_DELAY {
        true
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        false
    }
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

    #[test]
    fn a_prompt_is_not_armed_until_it_has_been_showing_for_a_while_and_a_new_one_starts_over() {
        let ctx = egui::Context::default();
        let mut since = None;
        assert!(!prompt_armed(&mut since, "richiesta-1", &ctx), "just appeared");
        // pretend it has been there a second
        since.as_mut().unwrap().1 -= std::time::Duration::from_secs(1);
        assert!(prompt_armed(&mut since, "richiesta-1", &ctx));
        // a different request replaces it: the wait begins again
        assert!(!prompt_armed(&mut since, "richiesta-2", &ctx));
    }
}
