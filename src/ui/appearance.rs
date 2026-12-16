//! The theme choice (follow the system, or always light, or always dark) and the interface language.
//!
//! Each is remembered in a one-word file beside the vault. The choice is not secret, so it is a plain file, and it can
//! be read on the lock screen, before anything is unlocked.

use crate::vault::data_dir;
use eframe::egui;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub(super) fn preference(self) -> egui::ThemePreference {
        match self {
            Appearance::System => egui::ThemePreference::System,
            Appearance::Light => egui::ThemePreference::Light,
            Appearance::Dark => egui::ThemePreference::Dark,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    /// Anything but a known word means "follow the system".
    fn from_word(s: &str) -> Appearance {
        match s.trim() {
            "light" => Appearance::Light,
            "dark" => Appearance::Dark,
            _ => Appearance::System,
        }
    }
}

fn path() -> PathBuf {
    data_dir().join("appearance")
}

pub(super) fn load() -> Appearance {
    std::fs::read_to_string(path())
        .map(|s| Appearance::from_word(&s))
        .unwrap_or_default()
}

/// Remembers the choice. A failure only means the choice is not kept for the next start.
pub(super) fn save(a: Appearance) {
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, a.word());
}

/// Switches the interface language now and remembers it (see `crate::i18n`).
pub(super) fn set_language(l: crate::i18n::Lang) {
    crate::i18n::set(l);
    crate::i18n::save_in(&data_dir(), l);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_survives_a_round_trip_and_junk_means_the_system() {
        for a in [Appearance::System, Appearance::Light, Appearance::Dark] {
            assert_eq!(Appearance::from_word(a.word()), a);
        }
        assert_eq!(Appearance::from_word(" dark\n"), Appearance::Dark);
        assert_eq!(Appearance::from_word("purple"), Appearance::System);
        assert_eq!(Appearance::from_word(""), Appearance::System);
    }
}
