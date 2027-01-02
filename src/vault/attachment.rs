//! A file kept in an item: a scan of a document, a list of recovery codes, a certificate.
//!
//! It is part of the vault's contents, sealed and saved with them, so that a backup, a copy on another computer and a merge
//! have it without doing anything more. The price is that every save writes all of it again: hence the limits.

use crate::textsafe;
use crate::vault::new_id;
use base64::{Engine, display::Base64Display, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::sync::Arc;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

/// The most bytes in one file.
pub const MAX_FILE: usize = 10 * 1024 * 1024;
/// The most bytes in all the files of a vault together.
pub const MAX_TOTAL: usize = 25 * 1024 * 1024;
/// The most bytes in a name: file systems stop at 255, and a number may be added when it is saved.
const MAX_NAME: usize = 200;

/// What is in a file. It never changes, and copies of an item share it: they are made at every frame. Wiped with the last.
#[derive(Clone)]
pub struct Content(Arc<Zeroizing<Vec<u8>>>);

impl Content {
    pub fn new(bytes: Vec<u8>) -> Self {
        Content(Arc::new(Zeroizing::new(bytes)))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl PartialEq for Content {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl std::fmt::Debug for Content {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Content({} bytes)", self.0.len())
    }
}

impl Serialize for Content {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        // a little at a time, straight to where it goes
        to.collect_str(&Base64Display::new(self.bytes(), &B64))
    }
}

impl<'de> Deserialize<'de> for Content {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Text;
        impl de::Visitor<'_> for Text {
            type Value = Content;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("base64")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Content, E> {
                B64.decode(text).map(Content::new).map_err(|_| E::custom("not base64"))
            }
        }
        from.deserialize_str(Text)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Attachment {
    pub id: String,
    /// The file's name, without the folder it was in.
    pub name: String,
    pub added: i64,
    #[zeroize(skip)]
    pub content: Content,
}

impl Attachment {
    pub fn new(name: &str, bytes: Vec<u8>) -> Self {
        Attachment {
            id: new_id(),
            name: safe_name(name),
            added: crate::time::now(),
            content: Content::new(bytes),
        }
    }

    pub fn size(&self) -> usize {
        self.content.bytes().len()
    }

    /// Whether the two are the same file, whenever each was added.
    pub fn same_file(&self, other: &Attachment) -> bool {
        self.name == other.name && self.content == other.content
    }
}

/// `name` as a file can be called on every system: a name alone, never a path, a hidden file or a device of Windows. The end
/// says what kind of file it is, so a long one is cut before it. A name made here is not changed by doing it again: files
/// are compared by it.
pub fn safe_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !textsafe::is_hidden(*c))
        .map(|c| if r#"/\:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    let edge = |c: char| c == '.' || c.is_whitespace();
    let name = name.trim_matches(edge);
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) if end.len() <= 20 && !end.contains(char::is_whitespace) => (stem, format!(".{end}")),
        _ => (name, String::new()),
    };
    let fits = |stem: &str| cut(stem, MAX_NAME - end.len()).to_string();
    let mut stem = fits(stem);
    let first = stem.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let numbered = |of: &str| {
        let n = first.strip_prefix(of).unwrap_or("").chars().collect::<Vec<_>>();
        matches!(n.as_slice(), ['0'..='9' | '¹' | '²' | '³'])
    };
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&first.as_str()) || numbered("COM") || numbered("LPT")
    {
        stem = fits(&format!("_{stem}"));
    }
    // the cut may have left one of these at the end
    match format!("{stem}{end}").trim_end_matches(edge) {
        "" => "file".into(),
        name => name.into(),
    }
}

/// `name`, with a number before its end if it is taken: "scan (2).pdf".
pub fn free_name(name: &str, mut free: impl FnMut(&str) -> bool) -> String {
    let name = safe_name(name);
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) => (stem, format!(".{end}")),
        None => (name.as_str(), String::new()),
    };
    let numbered = (2..).map(|n| format!("{stem} ({n}){end}"));
    let mut all = std::iter::once(name.clone()).chain(numbered);
    all.find(|n| free(n)).unwrap_or_default()
}

/// The beginning of `text`, of at most `max` bytes.
fn cut(text: &str, max: usize) -> &str {
    let end = text
        .char_indices()
        .map(|(at, c)| at + c.len_utf8())
        .take_while(|end| *end <= max)
        .last();
    text.get(..end.unwrap_or(0)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_file_is_written_as_base64_and_read_back() {
        let a = Attachment::new("scan.pdf", vec![0, 1, 254, 255]);
        let text = serde_json::to_string(&a).unwrap();
        assert!(text.contains(r#""content":"AAH+/w==""#), "{text}");
        assert_eq!(serde_json::from_str::<Attachment>(&text).unwrap(), a);
        assert!(serde_json::from_str::<Content>(r#""not base64!""#).is_err());
        // not looked for in the whole: the identifier is random and has digits of its own
        let content = &a.content;
        assert_eq!(
            format!("{content:?}"),
            "Content(4 bytes)",
            "a log never has the contents"
        );
        assert!(format!("{a:?}").contains("content: Content(4 bytes)"));
    }

    #[test]
    fn a_name_is_only_a_name() {
        for (given, name) in [
            ("scan.pdf", "scan.pdf"),
            ("Perché no? è così.txt", "Perché no_ è così.txt"),
            ("../../.ssh/config", "_.._.ssh_config"),
            (r"C:\Users\me\key.pem", "C__Users_me_key.pem"),
            (".bashrc", "bashrc"),
            ("", "file"),
            ("...", "file"),
            ("invoice\u{202e}fdp.exe", "invoicefdp.exe"),
            ("con.txt", "_con.txt"),
            ("LPT1", "_LPT1"),
            ("COM²", "_COM²"),
            ("complete.txt", "complete.txt"),
            ("report. ", "report"),
        ] {
            assert_eq!(safe_name(given), name, "{given:?}");
        }
        let long = safe_name(&format!("{}.pdf", "è".repeat(300)));
        assert!(long.len() <= MAX_NAME && long.ends_with("è.pdf"), "{long}");
    }

    #[test]
    fn a_name_that_was_cut_stays_as_it_is() {
        let a = |n| "a".repeat(n);
        for long in [
            // what is left after the last dot is now short enough to say the kind of file
            format!("{}..{}", a(185), a(30)),
            format!("{} .{}", a(185), a(30)),
            format!("CON.{}", a(300)),
            format!("CON{}x", " ".repeat(300)),
            format!("{}. . .{}", a(195), a(30)),
        ] {
            let safe = safe_name(&long);
            assert!(safe.len() <= MAX_NAME, "{safe}");
            assert_eq!(safe_name(&safe), safe);
        }
    }

    proptest! {
        #[test]
        fn any_name_can_be_given_to_a_file(name in "\\PC{0,40}|[./\\\\ :a-c]{0,12}|.{0,300}|(CON|LPT1)?[. ]{0,2}[a. ]{170,210}") {
            let safe = safe_name(&name);
            prop_assert!(!safe.is_empty() && safe.len() <= MAX_NAME);
            prop_assert!(!safe.starts_with('.') && !safe.contains(['/', '\\', ':', '\0']));
            prop_assert!(!safe.ends_with(['.', ' ']));
            prop_assert_eq!(safe_name(&safe), safe, "naming it again changes nothing");
        }

        #[test]
        fn any_text_is_refused_or_read(text in ".{0,60}") {
            let _ = serde_json::from_value::<Content>(serde_json::Value::String(text));
        }
    }
}
