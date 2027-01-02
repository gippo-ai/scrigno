//! `{REF:P@I:…}`: a value that is that of another entry, as KeePass writes it
//! (<https://keepass.info/help/base/fieldrefs.html>).

use super::entry::Entry;
use std::cell::Cell;
use std::collections::HashMap;

/// The values one can refer to, by their letter.
const FIELDS: [(char, &str); 5] = [
    ('T', "Title"),
    ('U', "UserName"),
    ('P', "Password"),
    ('A', "URL"),
    ('N', "Notes"),
];

/// How many references in a row are followed, how many in all, and how much text they can make: two entries can refer to each
/// other, and a few that do so twice would fill the memory.
const MAX_DEPTH: usize = 8;
const MAX_STEPS: usize = 100_000;
const MAX_TEXT: usize = 64 * 1024 * 1024;

pub(super) struct References {
    values: Vec<[String; 5]>,
    /// The entry with this value, by the letter of what was looked for (`I` is the identifier).
    by: HashMap<(char, String), usize>,
    steps: Cell<usize>,
    room: Cell<usize>,
}

/// A value that has a place of its own in an item, where anyone who looks at it reads it.
fn always_shown(key: &str) -> bool {
    FIELDS.iter().any(|(letter, name)| *letter != 'P' && *name == key) || key.starts_with("KP2A_URL")
}

/// What comes before the first reference, what it asks for, and what follows.
fn first(text: &str) -> Option<(&str, &str, &str)> {
    let start = text.match_indices('{').map(|(at, _)| at).find(|at| {
        let start = text.get(*at..*at + 5);
        start.is_some_and(|s| s.eq_ignore_ascii_case("{REF:"))
    })?;
    let (asked, rest) = text.get(start + 5..)?.split_once('}')?;
    Some((text.get(..start)?, asked, rest))
}

impl References {
    pub fn of(entries: &[Entry]) -> References {
        let mut found = References {
            values: vec![],
            by: HashMap::new(),
            steps: Cell::new(MAX_STEPS),
            room: Cell::new(MAX_TEXT),
        };
        if !entries.iter().flat_map(|e| &e.values).any(|v| first(&v.text).is_some()) {
            return found;
        }
        // where two have the same title, one that is not in the recycle bin
        for binned in [false, true] {
            for entry in entries.iter().filter(|e| e.binned == binned) {
                let at = found.values.len();
                let id = entry.id.iter().map(|b| format!("{b:02X}")).collect();
                found.by.entry(('I', id)).or_insert(at);
                let values = FIELDS.map(|(letter, key)| {
                    let value = entry.get(key).to_string();
                    found.by.entry((letter, value.to_lowercase())).or_insert(at);
                    value
                });
                found.values.push(values);
            }
        }
        found
    }

    /// Put in place of each reference what it stands for. One that leads nowhere stays as it is, and so does one to a password
    /// in a value that is always shown in the open; any other value with a password in it becomes a hidden one.
    pub fn resolve(&self, entry: &mut Entry) {
        if self.values.is_empty() {
            return;
        }
        for value in &mut entry.values {
            if first(&value.text).is_none() {
                continue;
            }
            let mut secret = false;
            let text = self.text(&value.text, MAX_DEPTH, &mut secret);
            if secret && always_shown(&value.key) {
                continue;
            }
            value.hidden |= secret;
            value.text = text;
        }
    }

    /// `secret` is set when a password is part of what comes out.
    fn text(&self, text: &str, depth: usize, secret: &mut bool) -> String {
        let (mut out, mut rest) = (String::new(), text);
        while let Some((before, asked, after)) = first(rest) {
            out += before;
            match self.value(asked).filter(|_| depth > 0) {
                Some((value, password)) => {
                    *secret |= password;
                    out += &self.text(value, depth - 1, secret);
                }
                None => {
                    out += &format!("{{REF:{asked}}}");
                }
            }
            rest = after;
        }
        out + rest
    }

    /// `P@I:0123…`: the password of the entry with that identifier. The second value says whether it is a password.
    fn value(&self, asked: &str) -> Option<(&str, bool)> {
        let (what, whose) = asked.split_once(':')?;
        let (want, by) = what.split_once('@')?;
        let letter = |s: &str| s.parse::<char>().ok().map(|c| c.to_ascii_uppercase());
        let (want, by) = (letter(want)?, letter(by)?);
        let whose = if by == 'I' {
            whose.to_ascii_uppercase()
        } else {
            whose.to_lowercase()
        };
        let entry = self.values.get(*self.by.get(&(by, whose))?)?;
        let value = FIELDS
            .iter()
            .position(|(l, _)| *l == want)
            .map(|at| entry[at].as_str())?;
        self.steps.set(self.steps.get().checked_sub(1)?);
        self.room.set(self.room.get().checked_sub(value.len())?);
        Some((value, want == 'P'))
    }
}
