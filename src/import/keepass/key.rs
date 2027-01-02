//! The password and the key file, as the one key KeePass makes of them.

use super::{Keys, xml};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use data_encoding::HEXLOWER_PERMISSIVE as HEX;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

type Key = Zeroizing<[u8; 32]>;

fn hash(bytes: &[u8]) -> Key {
    Zeroizing::new(Sha256::digest(bytes).into())
}

/// The hash of the keys one after the other. Two of them for a key file and no password: nobody can see whether the database has
/// an empty one, which is not the same as none.
pub(super) fn composites(keys: &Keys) -> Result<Vec<Key>, String> {
    let password = hash(keys.password.as_bytes());
    let Some(file) = keys.key_file.as_deref() else {
        return Ok(vec![hash(&*password)]);
    };
    let file = from_file(file)?;
    let both = Zeroizing::new([*password, *file].concat());
    let mut all = vec![hash(&both)];
    if keys.password.is_empty() {
        all.insert(0, hash(&*file));
    }
    Ok(all)
}

/// The key in a key file. Any file can be one: those made by the programs are told from what is in them.
pub(super) fn from_file(file: &[u8]) -> Result<Key, String> {
    if let Some(key) = from_xml(file) {
        return key;
    }
    if let Ok(raw) = file.try_into() {
        return Ok(Zeroizing::new(raw));
    }
    if file.len() == 64
        && let Some(key) = HEX.decode(file).ok().and_then(|k| k.try_into().ok())
    {
        return Ok(Zeroizing::new(key));
    }
    Ok(hash(file))
}

/// Nothing if the file is not of that kind.
fn from_xml(file: &[u8]) -> Option<Result<Key, String>> {
    let text = std::str::from_utf8(file).ok()?;
    let doc = xml::parse(text).ok()?;
    let root = doc.root_element();
    if !root.has_tag_name("KeyFile") {
        return None;
    }
    let data = xml::at(root, &["Key", "Data"])?;
    let version = xml::at(root, &["Meta", "Version"]).and_then(|v| v.text()).unwrap_or("");
    let value: String = data.text().unwrap_or("").split_whitespace().collect();
    let key = if version.trim().starts_with("1.") {
        B64.decode(value).ok()
    } else {
        // version 2 has the first bytes of its hash beside it
        let sum = data
            .attribute("Hash")
            .and_then(|h| HEX.decode(h.trim().as_bytes()).ok());
        let key = HEX.decode(value.as_bytes()).ok();
        key.filter(|k| sum.is_some_and(|sum| sum.len() == 4 && hash(k).starts_with(&sum)))
    };
    let key = key.and_then(|k| k.try_into().ok()).map(Zeroizing::new);
    Some(key.ok_or_else(|| t!("The key file is damaged", "Il file chiave è danneggiato").into()))
}
