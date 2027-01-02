//! From the contents to what the import shows: the folders are gone through, and each entry read before any becomes an item,
//! since one can refer to another.

use super::refs::References;
use super::seal::{Contents, gunzip};
use super::xml::{self, Clear, child, children};
use super::{agent, codes, damaged};
use crate::import::files::attach;
use crate::import::item::{blank, dates, name, old_passwords, push};
use crate::import::{Found, Group, LeftOut, Source, passkey};
use crate::time::{fmt_time, parse_iso};
use crate::vault::{Category, FieldKind, Item, MAX_FILE, MAX_TOTAL};
use roxmltree::Node;
use std::collections::HashMap;

/// A named value of an entry.
pub(in crate::import) struct Value {
    pub key: String,
    pub text: String,
    pub hidden: bool,
}

/// An entry as it is in the file.
#[derive(Default)]
pub(super) struct Entry<'a, 'i> {
    pub id: Vec<u8>,
    pub values: Vec<Value>,
    /// In the recycle bin. Others can still refer to it.
    pub binned: bool,
    tags: Vec<String>,
    created: Option<i64>,
    updated: Option<i64>,
    expires: Option<i64>,
    old: Vec<(Option<i64>, String)>,
    /// A name, and the element that says what is in it.
    files: Vec<(String, Node<'a, 'i>)>,
}

impl Entry<'_, '_> {
    pub fn get(&self, key: &str) -> &str {
        self.values.iter().find(|v| v.key == key).map_or("", |v| &v.text)
    }

    /// Take a value out, so that it does not become a field too.
    pub fn take(&mut self, key: &str) -> String {
        let at = self.values.iter().position(|v| v.key == key);
        at.map(|at| self.values.remove(at).text).unwrap_or_default()
    }
}

/// How deep the name of a folder goes, and how long each part of it can be.
const MAX_DEPTH: usize = 20;
const MAX_FOLDER: usize = 100;

pub(super) fn found(contents: Contents) -> Result<Found, String> {
    let doc = xml::parse(contents.xml()?)?;
    let clear = Clear::of(&doc, &contents.protection)?;
    let root = clear.root;
    if !root.has_tag_name("KeePassFile") {
        return Err(damaged());
    }
    let meta = child(root, "Meta");
    let told = meta.map(|m| clear.text_in(m, "HeaderHash")).unwrap_or_default();
    if let Some(hash) = contents.header_hash
        && !told.is_empty()
        && xml::base64(&told).as_deref() != Some(&hash[..])
    {
        return Err(damaged());
    }
    let mut entries = read(&clear, meta)?;
    let references = References::of(&entries);
    for entry in &mut entries {
        references.resolve(entry);
    }
    let mut left_out = LeftOut {
        binned: entries.iter().filter(|e| e.binned).count(),
        ..Default::default()
    };
    let mut files = Files {
        contents: &contents,
        clear: &clear,
        inside: inside(meta),
        room: MAX_TOTAL,
        work: MAX_WORK,
    };
    let mut items = Vec::new();
    for entry in entries.into_iter().filter(|e| !e.binned) {
        item(entry, &mut files, &mut items, &mut left_out);
    }
    Ok(Found {
        source: Source::KeePass,
        groups: vec![Group {
            name: String::new(),
            items,
        }],
        left_out,
    })
}

/// Every entry of every folder, in the order of the file.
fn read<'a, 'i>(clear: &Clear<'a, 'i>, meta: Option<Node>) -> Result<Vec<Entry<'a, 'i>>, String> {
    let setting = |name: &str| meta.map(|m| clear.text_in(m, name)).unwrap_or_default();
    // a bin that was turned off is a folder like the others
    let bin = xml::base64(&setting("RecycleBinUUID")).filter(|id| id.iter().any(|b| *b != 0));
    let bin = bin.filter(|_| !setting("RecycleBinEnabled").eq_ignore_ascii_case("false"));
    let top = xml::at(clear.root, &["Root", "Group"]).ok_or_else(damaged)?;
    let mut entries = Vec::new();
    // not a function that calls itself: a made-up file can have folders inside folders without end
    let mut left = vec![(top, Vec::<String>::new(), false)];
    while let Some((group, path, binned)) = left.pop() {
        let id = xml::base64(&clear.text_in(group, "UUID"));
        let binned = binned || (bin.is_some() && id == bin);
        let folder = path.join("/");
        let notes = clear.text_in(group, "Notes");
        if !notes.trim().is_empty() {
            let mut note = folder_notes(clear.text_in(group, "Name"), notes, &folder, binned);
            (note.created, note.updated, _) = times(clear, group);
            entries.push(note);
        }
        for node in children(group, "Entry") {
            let mut entry = entry(clear, node);
            entry.binned = binned;
            if !folder.is_empty() {
                entry.tags.insert(0, folder.clone());
            }
            entries.push(entry);
        }
        let inner: Vec<_> = children(group, "Group").collect();
        for group in inner.into_iter().rev() {
            let mut path = path.clone();
            let name = clear.text_in(group, "Name");
            if path.len() < MAX_DEPTH && !name.trim().is_empty() {
                path.push(name.trim().chars().take(MAX_FOLDER).collect());
            }
            left.push((group, path, binned));
        }
    }
    Ok(entries)
}

/// The notes of a folder, which here have a place only as an item.
fn folder_notes<'a, 'i>(title: String, notes: String, folder: &str, binned: bool) -> Entry<'a, 'i> {
    let value = |key: &str, text| Value {
        key: key.into(),
        text,
        hidden: false,
    };
    Entry {
        values: vec![value("Title", title), value("Notes", notes)],
        binned,
        tags: Some(folder)
            .filter(|f| !f.is_empty())
            .map(String::from)
            .into_iter()
            .collect(),
        ..Default::default()
    }
}

/// When an entry or a folder was made, when it was last changed, and when it expires, if it does.
fn times(clear: &Clear, node: Node) -> (Option<i64>, Option<i64>, Option<i64>) {
    let Some(times) = child(node, "Times") else {
        return (None, None, None);
    };
    let time = |name: &str| moment(&clear.text_in(times, name));
    let expires = clear.text_in(times, "Expires").eq_ignore_ascii_case("true");
    let end = time("ExpiryTime").filter(|_| expires);
    (time("CreationTime"), time("LastModificationTime"), end)
}

fn entry<'a, 'i>(clear: &Clear<'a, 'i>, node: Node<'a, 'i>) -> Entry<'a, 'i> {
    let (created, updated, expires) = times(clear, node);
    let mut entry = Entry {
        id: xml::base64(&clear.text_in(node, "UUID")).unwrap_or_default(),
        tags: clear
            .text_in(node, "Tags")
            .split([';', ','])
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        created,
        updated,
        expires,
        ..Default::default()
    };
    for string in children(node, "String") {
        let Some(value) = child(string, "Value") else { continue };
        entry.values.push(Value {
            key: clear.text_in(string, "Key"),
            text: clear.text(value),
            hidden: ["Protected", "ProtectInMemory"].iter().any(|a| xml::is_true(value, a)),
        });
    }
    let address = clear.text_in(node, "OverrideURL");
    if !address.trim().is_empty() {
        entry.values.push(Value {
            key: t!("Address to open", "Indirizzo da aprire").into(),
            text: address,
            hidden: false,
        });
    }
    for file in children(node, "Binary") {
        if let Some(value) = child(file, "Value") {
            entry.files.push((clear.text_in(file, "Key"), value));
        }
    }
    entry.old = history(clear, node, entry.updated, entry.get("Password"));
    entry
}

/// The passwords the entry had, each with the moment it was changed: that of the next version with another one.
fn history(clear: &Clear, node: Node, updated: Option<i64>, now: &str) -> Vec<(Option<i64>, String)> {
    let Some(history) = child(node, "History") else {
        return vec![];
    };
    let mut versions: Vec<(Option<i64>, String)> = children(history, "Entry")
        .map(|old| {
            let when = xml::at(old, &["Times", "LastModificationTime"]);
            let password = children(old, "String").find(|s| clear.text_in(*s, "Key") == "Password");
            (
                when.and_then(|w| moment(&clear.text(w))),
                password.map(|p| clear.text_in(p, "Value")).unwrap_or_default(),
            )
        })
        .collect();
    versions.sort_by_key(|(when, _)| *when);
    versions.push((updated, now.into()));
    let changed = versions.windows(2).filter(|w| w[0].1 != w[1].1);
    // the value of another entry was never written here
    let own = changed.filter(|w| !w[0].1.to_ascii_uppercase().contains("{REF:"));
    own.map(|w| (w[1].0, w[0].1.clone())).collect()
}

/// A moment as version 3.1 writes it, in words, and version 4, in seconds from the year 1.
fn moment(text: &str) -> Option<i64> {
    const YEAR_1: i64 = 62_135_596_800;
    parse_iso(text.trim()).or_else(|| {
        let bytes: [u8; 8] = xml::base64(text)?.try_into().ok()?;
        i64::from_le_bytes(bytes).checked_sub(YEAR_1)
    })
}

/// The attached files of version 3.1, by their number.
fn inside<'a, 'i>(meta: Option<Node<'a, 'i>>) -> HashMap<&'a str, Node<'a, 'i>> {
    let list = meta.and_then(|m| child(m, "Binaries"));
    let all = list.into_iter().flat_map(|l| children(l, "Binary"));
    all.filter_map(|b| Some((b.attribute("ID")?, b))).collect()
}

/// How much is decoded and unpacked, in all, to look for attached files: entries without end can name the same large one, or a
/// small one that unpacks to a large one, and each look costs. Less in the tests, to be quick.
const MAX_WORK: usize = if cfg!(test) { 20 << 20 } else { 1 << 30 };

/// Where the attached files are, and how much can still be taken of them.
struct Files<'c, 'a, 'i> {
    contents: &'c Contents,
    clear: &'c Clear<'a, 'i>,
    inside: HashMap<&'a str, Node<'a, 'i>>,
    room: usize,
    work: usize,
}

impl Files<'_, '_, '_> {
    /// What is in the file `value` stands for, unless it is missing or too large.
    fn take(&mut self, value: Node) -> Option<Vec<u8>> {
        let max = self.room.min(MAX_FILE);
        let bytes = match (value.attribute("Ref"), &self.contents.files) {
            (Some(at), Some(_)) => {
                let bytes = self.contents.file(at.parse().ok()?)?;
                (bytes.len() <= max).then(|| bytes.to_vec())?
            }
            (Some(at), None) => self.decode(*self.inside.get(at)?, max)?,
            (None, _) => self.decode(value, max)?,
        };
        self.room -= bytes.len();
        Some(bytes)
    }

    fn decode(&mut self, node: Node, max: usize) -> Option<Vec<u8>> {
        self.work = self.work.checked_sub(node.text().unwrap_or("").len())?;
        let bytes = self.clear.bytes(node)?;
        if xml::is_true(node, "Compressed") && !bytes.is_empty() {
            let bytes = gunzip(&bytes, max as u64).flatten();
            // one that is too large was unpacked up to there all the same
            let cost = bytes.as_ref().map_or(max, Vec::len);
            self.work = self.work.saturating_sub(cost);
            return bytes;
        }
        (bytes.len() <= max).then_some(bytes)
    }
}

/// The address, and those that KeePassXC and the browser plug-ins keep in `KP2A_URL`, `KP2A_URL_1` and so on.
fn addresses(entry: &mut Entry) -> Vec<String> {
    let mut all = vec![entry.take("URL")];
    all.extend(
        entry
            .values
            .extract_if(.., |v| v.key.starts_with("KP2A_URL"))
            .map(|v| v.text),
    );
    let mut found: Vec<String> = Vec::new();
    for url in all {
        let url = url.trim();
        // between quotes: that very page, which here is for the person to say
        let url = url.strip_prefix('"').and_then(|u| u.strip_suffix('"')).unwrap_or(url);
        if !url.is_empty() && !found.iter().any(|u| u == url) {
            found.push(url.into());
        }
    }
    found
}

fn item(mut entry: Entry, files: &mut Files, items: &mut Vec<Item>, left_out: &mut LeftOut) {
    let mut item = blank(Category::Login);
    let title = entry.take("Title");
    item.username = entry.take("UserName");
    item.password = entry.take("Password");
    item.notes = entry.take("Notes");
    item.urls = addresses(&mut entry);
    name(&mut item, &title);
    dates(&mut item, entry.created, entry.updated);
    for tag in entry.tags {
        if !item.tags.contains(&tag) {
            item.tags.push(tag);
        }
    }
    let old = entry.old.iter().map(|(when, password)| (*when, password.as_str()));
    old_passwords(&mut item, old);
    item.otp = codes::take(&mut entry.values, &title).unwrap_or_default();
    match passkey::from_keepass(&mut entry.values, entry.created) {
        Some(Some(p)) => item.passkeys.push(p),
        Some(None) => left_out.passkeys += 1,
        None => {}
    }
    for value in std::mem::take(&mut entry.values) {
        let kind = if value.hidden || codes::is_secret(&value.key) {
            FieldKind::Concealed
        } else {
            FieldKind::Text
        };
        push(&mut item, &value.key, value.text, kind);
    }
    if let Some(when) = entry.expires {
        push(&mut item, t!("Expires", "Scade"), fmt_time(when), FieldKind::Text);
    }
    for (name, value) in entry.files {
        let bytes = files.take(value);
        left_out.files += attach(&mut item.attachments, vec![(name, bytes)], None);
    }
    let signs_in = !(item.username.is_empty() && item.password.is_empty() && item.otp.is_empty());
    if !signs_in && item.urls.is_empty() && item.passkeys.is_empty() {
        item.category = Category::SecureNote;
    }
    let key = agent::key(&mut item, left_out);
    items.push(item);
    items.extend(key);
}
