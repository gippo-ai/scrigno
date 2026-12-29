//! A shortcut that works in every program. The system is asked for one combination and says when it is pressed: Scrigno
//! never sees any other key, and needs no permission for it (ADR 0008).

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(any(target_os = "macos", windows)), path = "other.rs")]
mod system;

use crate::i18n::Lang;

/// Whether this system has such shortcuts for Scrigno.
pub const SUPPORTED: bool = cfg!(any(target_os = "macos", windows));

/// A key that may end a combination. A letter or a digit is the one in capitals.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Space,
    Char(char),
    Function(u8),
}

/// A combination of keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Keys {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// The command key of a Mac. The Windows key is left to Windows.
    pub command: bool,
    pub key: Key,
}

impl Default for Keys {
    fn default() -> Self {
        let mac = cfg!(target_os = "macos");
        Keys {
            control: !mac,
            alt: true,
            shift: mac,
            command: false,
            key: Key::Space,
        }
    }
}

impl Keys {
    /// Two modifiers at least: with one, a combination other programs use all the time (⌘C) could be lost to them.
    pub fn usable(self) -> bool {
        let modifiers = [self.control, self.alt, self.shift, self.command];
        let key = match self.key {
            Key::Space => true,
            Key::Char(c) => c.is_ascii_uppercase() || c.is_ascii_digit(),
            Key::Function(n) => (1..=12).contains(&n),
        };
        key && modifiers.iter().filter(|held| **held).count() >= 2 && (cfg!(target_os = "macos") || !self.command)
    }

    /// As it is kept in a file: `alt+shift+space`.
    pub fn text(self) -> String {
        let mut parts: Vec<String> = [
            (self.control, "control"),
            (self.alt, "alt"),
            (self.shift, "shift"),
            (self.command, "command"),
        ]
        .into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, name)| name.to_string())
        .collect();
        parts.push(match self.key {
            Key::Space => "space".into(),
            Key::Char(c) => c.to_ascii_lowercase().to_string(),
            Key::Function(n) => format!("f{n}"),
        });
        parts.join("+")
    }

    /// The combination written by [`Keys::text`], if it is one that may be used here.
    pub fn from_text(text: &str) -> Option<Keys> {
        let text = text.trim().to_ascii_lowercase();
        let mut parts: Vec<&str> = text.split('+').collect();
        let last = parts.pop()?;
        let mut chars = last.chars();
        let key = match (chars.next()?, chars.as_str()) {
            _ if last == "space" => Key::Space,
            (c, "") => Key::Char(c.to_ascii_uppercase()),
            ('f', number) => Key::Function(number.parse().ok()?),
            _ => return None,
        };
        let known = ["control", "alt", "shift", "command"];
        if parts.iter().any(|p| !known.contains(p)) {
            return None;
        }
        let held = |name| parts.contains(&name);
        let keys = Keys {
            control: held("control"),
            alt: held("alt"),
            shift: held("shift"),
            command: held("command"),
            key,
        };
        keys.usable().then_some(keys)
    }

    /// As the person reads it here: "⌥⇧Space" on a Mac, "Ctrl+Alt+Space" elsewhere.
    pub fn label(self) -> String {
        self.label_for(cfg!(target_os = "macos"), crate::i18n::lang())
    }

    fn label_for(self, mac: bool, lang: Lang) -> String {
        let shift = crate::i18n::pick(lang, "Shift+", "Maiusc+");
        let names = if mac {
            ["⌃", "⌥", "⇧", "⌘"]
        } else {
            ["Ctrl+", "Alt+", shift, "Win+"]
        };
        let mut label: String = [self.control, self.alt, self.shift, self.command]
            .into_iter()
            .zip(names)
            .filter(|(held, _)| *held)
            .map(|(_, name)| name)
            .collect();
        match self.key {
            Key::Space => label.push_str(crate::i18n::pick(lang, "Space", "Spazio")),
            Key::Char(c) => label.push(c),
            Key::Function(n) => label.push_str(&format!("F{n}")),
        }
        label
    }
}

/// A combination the system calls Scrigno for, until this is dropped.
pub struct Hotkey {
    _held: system::Held,
}

impl Hotkey {
    /// Ask for `keys`. `pressed` may run on any thread. Call it on the main one.
    pub fn register(keys: Keys, pressed: impl Fn() + Send + 'static) -> Result<Hotkey, String> {
        let refused = || {
            t!(
                "The system did not accept this shortcut: another program may have it. Choose another one.",
                "Il sistema non ha accettato questa scorciatoia: forse è di un altro programma. Scegline un'altra."
            )
            .to_string()
        };
        let held = keys.usable().then(|| system::hold(keys, Box::new(pressed))).flatten();
        held.map(|held| Hotkey { _held: held }).ok_or_else(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn keys(control: bool, alt: bool, shift: bool, command: bool, key: Key) -> Keys {
        Keys {
            control,
            alt,
            shift,
            command,
            key,
        }
    }

    #[test]
    fn the_first_choice_is_one_that_can_be_used() {
        assert!(Keys::default().usable());
        assert_eq!(Keys::from_text(&Keys::default().text()), Some(Keys::default()));
    }

    #[test]
    fn one_modifier_is_not_enough() {
        assert!(!keys(false, false, false, true, Key::Char('C')).usable());
        assert!(!keys(false, false, true, false, Key::Function(5)).usable());
        assert!(keys(true, true, false, false, Key::Char('K')).usable());
        assert!(!keys(true, true, false, false, Key::Char('è')).usable());
        assert!(!keys(true, true, false, false, Key::Function(13)).usable());
        assert_eq!(
            keys(true, false, false, true, Key::Char('K')).usable(),
            cfg!(target_os = "macos"),
            "the Windows key is left to Windows"
        );
    }

    #[test]
    fn labels_name_the_keys_of_the_system() {
        let k = keys(true, true, true, false, Key::Space);
        assert_eq!(k.label_for(true, Lang::En), "⌃⌥⇧Space");
        assert_eq!(k.label_for(false, Lang::En), "Ctrl+Alt+Shift+Space");
        assert_eq!(k.label_for(false, Lang::It), "Ctrl+Alt+Maiusc+Spazio");
        assert_eq!(
            keys(false, true, false, true, Key::Function(9)).label_for(true, Lang::It),
            "⌥⌘F9"
        );
    }

    #[test]
    fn a_damaged_file_gives_no_combination() {
        for bad in [
            "", "+", "space", "alt+space", "alt+shift+", "alt+shift+f0", "alt+shift+f99", "alt+shift+tab",
            "hyper+alt+shift+k", "alt+shift+é", "alt shift k", "alt+alt+k",
        ] {
            assert_eq!(Keys::from_text(bad), None, "{bad:?}");
        }
        assert_eq!(
            Keys::from_text(" Shift+ALT+k\n"),
            Some(keys(false, true, true, false, Key::Char('K')))
        );
    }

    proptest! {
        #[test]
        fn any_text_is_read_or_refused(text in "\\PC{0,30}|((control|alt|shift|command|f)\\+){0,4}\\PC{0,3}") {
            if let Some(keys) = Keys::from_text(&text) {
                prop_assert!(keys.usable());
                prop_assert_eq!(Keys::from_text(&keys.text()), Some(keys));
            }
        }
    }

    /// The real system takes a combination and lets it go. Nothing is pressed.
    #[cfg(windows)]
    #[test]
    fn the_system_takes_a_combination_and_gives_it_back() {
        let k = keys(true, true, true, false, Key::Function(11));
        let first = Hotkey::register(k, || {}).unwrap();
        assert!(Hotkey::register(k, || {}).is_err(), "taken");
        drop(first);
        assert!(Hotkey::register(k, || {}).is_ok(), "free again");
    }
}
