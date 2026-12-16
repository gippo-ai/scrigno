//! `scrigno://vault/item/field`: how a script names one secret.
//!
//! Three parts, each percent-encoded (a space is `%20`, a slash inside a name is `%2F`), so item names with spaces,
//! slashes or non-ASCII characters are unambiguous. The vault and the item match by name (ignoring case) or by id.

use std::fmt;

pub const SCHEME: &str = "scrigno://";
/// Longest accepted part, in decoded characters.
const PART_MAX: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub vault: String,
    pub item: String,
    pub field: String,
}

impl Reference {
    /// Whether `text` is written as a reference (it may still be malformed).
    pub fn looks_like(text: &str) -> bool {
        text.starts_with(SCHEME)
    }

    pub fn parse(text: &str) -> Result<Reference, String> {
        let rest = text.strip_prefix(SCHEME).ok_or_else(|| {
            tf!(
                "“{}” does not start with {SCHEME}",
                "«{}» non inizia con {SCHEME}",
                shown(text)
            )
        })?;
        let parts: Vec<&str> = rest.split('/').collect();
        let [vault, item, field] = parts.as_slice() else {
            return Err(tf!(
                "“{}” is not of the form {SCHEME}vault/item/field",
                "«{}» non ha la forma {SCHEME}archivio/elemento/campo",
                shown(text)
            ));
        };
        Ok(Reference {
            vault: decode(vault)?,
            item: decode(item)?,
            field: decode(field)?,
        })
    }
}

impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{SCHEME}{}/{}/{}",
            encode(&self.vault),
            encode(&self.item),
            encode(&self.field)
        )
    }
}

/// A reference as it may be shown in an error: short, and without control characters.
fn shown(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(80).collect()
}

fn decode(part: &str) -> Result<String, String> {
    let b = part.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = b.get(i + 1..i + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit));
            let Some(hex) = hex else {
                return Err(t!(
                    "a “%” in the reference is not followed by two hex digits",
                    "un «%» nel riferimento non è seguito da due cifre esadecimali"
                )
                .into());
            };
            out.push(u8::from_str_radix(std::str::from_utf8(hex).unwrap_or("zz"), 16).unwrap_or(0));
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).map_err(|_| {
        t!(
            "the reference is not valid UTF-8 text",
            "il riferimento non è testo UTF-8 valido"
        )
        .to_string()
    })?;
    if text.is_empty() {
        return Err(t!("the reference has an empty part", "il riferimento ha una parte vuota").into());
    }
    if text.chars().any(char::is_control) {
        return Err(t!(
            "the reference contains control characters",
            "il riferimento contiene caratteri di controllo"
        )
        .into());
    }
    if text.chars().count() > PART_MAX {
        return Err(t!(
            "a part of the reference is too long",
            "una parte del riferimento è troppo lunga"
        )
        .into());
    }
    Ok(text)
}

fn encode(part: &str) -> String {
    part.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn parses_three_parts_with_escapes() {
        let r = Reference::parse("scrigno://Personale/Mio%20Sito/password").unwrap();
        assert_eq!(
            (r.vault.as_str(), r.item.as_str(), r.field.as_str()),
            ("Personale", "Mio Sito", "password")
        );
        let r = Reference::parse("scrigno://Lavoro/a%2Fb/Chiave%20API").unwrap();
        assert_eq!(r.item, "a/b");
        assert_eq!(r.field, "Chiave API");
    }

    #[test]
    fn malformed_references_are_refused() {
        for bad in [
            "", "https://x/y/z", "scrigno://", "scrigno://a/b", "scrigno://a/b/c/d", "scrigno://a//c",
            "scrigno://a/b/%", "scrigno://a/b/%zz", "scrigno://a/b/%ff", "scrigno://a/b/%00", "scrigno://a/b/%0A",
        ] {
            assert!(Reference::parse(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn errors_do_not_echo_control_characters() {
        let e = Reference::parse("scrigno://a/b\n\x1b[31m").unwrap_err();
        assert!(!e.contains('\n') && !e.contains('\x1b'), "{e:?}");
    }

    proptest! {
        #[test]
        fn display_then_parse_is_the_identity(vault in "\\PC{1,20}", item in "\\PC{1,20}", field in "\\PC{1,20}") {
            let r = Reference { vault, item, field };
            prop_assert_eq!(Reference::parse(&r.to_string()), Ok(r));
        }

        #[test]
        fn parse_never_panics(text in any::<String>()) {
            let _ = Reference::parse(&text);
        }
    }
}
