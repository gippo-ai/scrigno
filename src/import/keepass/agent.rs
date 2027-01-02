//! SSH keys that KeePass (with KeeAgent) and KeePassXC give to an agent: attached files, with a second one that says which.

use super::xml::{at, parse};
use crate::import::LeftOut;
use crate::import::item::blank;
use crate::ssh::keys;
use crate::vault::{Category, Item};

const SETTINGS: &str = "KeeAgent.settings";

/// The item for Scrigno's agent, if `item` has a key for one. The file stays where it is, and so does all the rest: a login can
/// have a key too. The settings go when they have nothing more to say.
pub(super) fn key(item: &mut Item, left_out: &mut LeftOut) -> Option<Item> {
    let settings = item.attachments.iter().position(|a| a.name == SETTINGS)?;
    let name = attached(&text(item.attachments[settings].content.bytes()))?;
    let file = item.attachments.iter().find(|a| a.name == name)?;
    // the entry's password is that of the key, as both programs have it
    let private = text(file.content.bytes());
    let data = keys::import(&private, &item.password, &item.title);
    let data = data.or_else(|_| keys::import(&private, "", &item.title));
    let Ok(data) = data else {
        left_out.keys += 1;
        return None;
    };
    item.attachments.remove(settings);
    let mut key = blank(Category::SshKey);
    key.title.clone_from(&item.title);
    key.tags.clone_from(&item.tags);
    (key.created, key.updated) = (item.created, item.updated);
    key.ssh = Some(data);
    Some(key)
}

/// The name of the attached file, when the key is in one rather than in a file of the computer.
fn attached(settings: &str) -> Option<String> {
    let doc = parse(settings).ok()?;
    let location = at(doc.root_element(), &["Location"])?;
    let value = |name| at(location, &[name]).and_then(|n| n.text()).unwrap_or("");
    let name = value("AttachmentName");
    // compared with a name that went through the same rule
    (value("SelectedType") == "attachment" && !name.is_empty()).then(|| crate::vault::safe_name(name))
}

/// Text in UTF-8, or in UTF-16 with its mark, which is how these settings are written.
fn text(bytes: &[u8]) -> String {
    let wide = |unit: fn([u8; 2]) -> u16| {
        let units = bytes.as_chunks().0.iter().skip(1).map(|pair| unit(*pair));
        char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect()
    };
    match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').into(),
    }
}
