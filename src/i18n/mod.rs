//! The interface language: English (the default) or Italian.
//!
//! Every text a person reads is written in place as a pair, English first: `t!("Lock", "Blocca")` gives a
//! `&'static str`, `tf!("{n} items", "{n} elementi", n = 3)` a formatted `String`. Keeping both languages side by
//! side means a text cannot be missing in one of them, and `format!` checks the placeholders of both at compile time.
//! `t!` refuses a text with a `{` in it, so a placeholder can never reach the screen unfilled.
//!
//! The choice is one word in the file `language` beside the vault: not secret, readable before unlocking, and read
//! by the command line too. It is held in a process-wide atomic, read on every frame and set only from the settings.
//! Tests never change it (they would race each other): code under test reads English, and the pure [`pick`] is what
//! a test of the Italian side uses.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    En,
    It,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::It];

    /// The language's own name, the same in every language, so a person can find theirs.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::It => "Italiano",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::It => "it",
        }
    }

    /// A language code (`en`, `it`, `it-IT`, `IT`...). Anything else is `None`.
    pub fn from_code(s: &str) -> Option<Lang> {
        let s = s.trim();
        let primary = s.split(['-', '_']).next().unwrap_or("");
        match primary.to_ascii_lowercase().as_str() {
            "en" => Some(Lang::En),
            "it" => Some(Lang::It),
            _ => None,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The language in use now.
pub fn lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::It,
        _ => Lang::En,
    }
}

/// Switches the language for the whole process, from the next frame on.
pub fn set(l: Lang) {
    CURRENT.store(l as u8, Ordering::Relaxed);
}

/// The text for `l`: what `t!` and `tf!` expand to, and what tests call directly.
pub fn pick<T>(l: Lang, en: T, it: T) -> T {
    match l {
        Lang::En => en,
        Lang::It => it,
    }
}

/// Whether a text has no `{`: `t!` asserts this at compile time.
pub const fn plain(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' {
            return false;
        }
        i += 1;
    }
    true
}

fn path_in(dir: &Path) -> PathBuf {
    dir.join("language")
}

/// The saved choice in `dir`; English when there is none or it is unreadable.
pub fn load_from(dir: &Path) -> Lang {
    std::fs::read_to_string(path_in(dir))
        .ok()
        .and_then(|s| Lang::from_code(&s))
        .unwrap_or_default()
}

/// Remembers the choice in `dir`. A failure only means it is not kept for the next start.
pub fn save_in(dir: &Path, l: Lang) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(path_in(dir), l.code());
}

/// A fixed text in the current language: `t!("English", "Italiano")`.
macro_rules! t {
    ($en:literal, $it:literal $(,)?) => {{
        const _: () = assert!(
            $crate::i18n::plain($en) && $crate::i18n::plain($it),
            "a text with a placeholder needs tf!, not t!"
        );
        $crate::i18n::pick($crate::i18n::lang(), $en, $it)
    }};
}

/// A formatted text in the current language: `tf!("{n} items", "{n} elementi", n = count)` or with captured names.
macro_rules! tf {
    ($en:literal, $it:literal $(, $($arg:tt)*)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::En => format!($en $(, $($arg)*)?),
            $crate::i18n::Lang::It => format!($it $(, $($arg)*)?),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_is_the_default_and_codes_round_trip() {
        assert_eq!(Lang::default(), Lang::En);
        assert_eq!(lang(), Lang::En, "tests must never change the process language");
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), Some(l));
        }
        assert_eq!(Lang::from_code(" it-IT\n"), Some(Lang::It));
        assert_eq!(Lang::from_code("IT"), Some(Lang::It));
        assert_eq!(Lang::from_code("fr"), None);
        assert_eq!(Lang::from_code(""), None);
    }

    #[test]
    fn the_choice_is_kept_in_the_data_dir() {
        let dir = std::path::PathBuf::from("target/i18n-tests/kept");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load_from(&dir), Lang::En, "no file means English");
        save_in(&dir, Lang::It);
        assert_eq!(load_from(&dir), Lang::It);
        std::fs::write(path_in(&dir), "klingon").unwrap();
        assert_eq!(load_from(&dir), Lang::En, "junk means English");
    }

    #[test]
    fn the_macros_pick_and_format_both_sides() {
        assert_eq!(pick(Lang::It, "Lock", "Blocca"), "Blocca");
        assert_eq!(t!("Lock", "Blocca"), "Lock");
        let n = 3;
        assert_eq!(tf!("{n} items", "{n} elementi"), "3 items");
        assert_eq!(tf!("{} of {}", "{} di {}", 1, 2), "1 of 2");
        assert!(!plain("{n} items") && plain("Lock"));
    }
}
