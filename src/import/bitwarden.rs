//! Bitwarden's unencrypted JSON export: a list of items, and the folders or collections they are in. The format is
//! described at <https://bitwarden.com/help/condition-bitwarden-import/>.

use super::files::{Files, attach};
use super::item::{
    Address, address, all_text, blank, dates, fill, joined, known_field, list, month_year, name, old_passwords,
    one_time, push, ssh_key, text,
};
use super::{Found, Group, LeftOut, Source, passkey, unreadable};
use crate::export;
use crate::time::{now, parse_iso};
use crate::vault::{Category, Field, FieldKind, Item, known};
use serde_json::Value;
use std::collections::HashMap;

/// Where an export with attachments has them, in one folder for each item.
pub const FILES: &str = "attachments/";

pub(super) fn read(json: &str, files: Files) -> Result<Found, String> {
    let data: Value = serde_json::from_str(json).map_err(|_| unreadable())?;
    if data["encrypted"] == true {
        return Err(t!(
            "This export is encrypted: export again from Bitwarden choosing the plain JSON format",
            "Questa esportazione è cifrata: esporta di nuovo da Bitwarden scegliendo il formato JSON semplice"
        )
        .into());
    }
    if !data["items"].is_array() {
        return Err(unreadable());
    }
    // a folder and a shared collection both become a tag: an item can be in more than one
    let folders: HashMap<&str, &str> = ["folders", "collections"]
        .iter()
        .flat_map(|k| list(&data, k))
        .map(|f| (text(f, "id"), text(f, "name")))
        .collect();
    let mut left_out = LeftOut::default();
    let mut items: Vec<Item> = list(&data, "items")
        .iter()
        .map(|i| item(i, &folders, &mut left_out))
        .collect();
    let ids: Vec<&str> = list(&data, "items").iter().map(|i| text(i, "id")).collect();
    left_out.files = attachments(&mut items, &ids, files);
    Ok(Found {
        source: Source::Bitwarden,
        groups: vec![Group {
            name: String::new(),
            items,
        }],
        left_out,
    })
}

/// Attach the files beside the list. The folder has the identifier of the item in Scrigno's own export, and in Bitwarden's its
/// name. Where two items have that name nobody can tell whose the files are: they go into a note of their own. Returns how many
/// are left out.
fn attachments(items: &mut Vec<Item>, ids: &[&str], mut files: Files) -> usize {
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (at, item) in items.iter().enumerate() {
        by_name.entry(folder_of(&item.title)).or_default().push(at);
    }
    let by_id: HashMap<&str, usize> = ids.iter().enumerate().map(|(at, id)| (*id, at)).collect();
    let mut lost = 0;
    while let Some(folder) = files.next_folder(FILES) {
        let found = files.take(&format!("{FILES}{folder}/"));
        let named = by_name.get(folder.trim()).map_or(&[][..], Vec::as_slice);
        let at = match (by_id.get(folder.as_str()), named) {
            (Some(at), _) | (None, [at]) => *at,
            _ => {
                let mut note = blank(Category::SecureNote);
                name(&mut note, &folder);
                items.push(note);
                items.len() - 1
            }
        };
        lost += attach(&mut items[at].attachments, found, None);
    }
    // beside the folders: of no item
    lost + files.take(FILES).len()
}

/// The folder for the files of an item with this name.
fn folder_of(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars().map(|c| if r#"/\><:"|?*"#.contains(c) { '_' } else { c }) {
        if c != '_' || !out.ends_with('_') {
            out.push(c);
        }
    }
    out
}

fn item(v: &Value, folders: &HashMap<&str, &str>, left_out: &mut LeftOut) -> Item {
    let mut item = blank(match v["type"].as_i64() {
        Some(1) => Category::Login,
        Some(3) => Category::CreditCard,
        Some(4) => Category::Identity,
        _ => Category::SecureNote,
    });
    let login = &v["login"];
    item.urls = list(login, "uris")
        .iter()
        .map(|u| text(u, "uri"))
        .filter(|u| !u.is_empty())
        .map(Into::into)
        .collect();
    name(&mut item, text(v, "name"));
    item.notes = text(v, "notes").into();
    item.favorite = v["favorite"] == true;
    item.archived = v["archivedDate"].is_string();
    dates(
        &mut item,
        parse_iso(text(v, "creationDate")),
        parse_iso(text(v, "revisionDate")),
    );
    if v["deletedDate"].is_string() {
        // from today: the trash is emptied of what has been there for 30 days
        item.trashed_at = Some(now());
    }
    let collections = list(v, "collectionIds").iter().filter_map(Value::as_str);
    for id in collections.chain([text(v, "folderId")]) {
        if let Some(folder) = folders.get(id).filter(|f| !f.is_empty()) {
            item.tags.push((*folder).into());
        }
    }
    let old = list(v, "passwordHistory").iter();
    old_passwords(
        &mut item,
        old.map(|o| (parse_iso(text(o, "lastUsedDate")), text(o, "password"))),
    );
    item.username = text(login, "username").into();
    item.password = text(login, "password").into();
    let code = text(login, "totp");
    if !code.is_empty() {
        one_time(&mut item, t!("One-time code", "Codice monouso"), code);
    }
    ssh_key(&mut item, text(&v["sshKey"], "privateKey"), left_out);
    card(&mut item, &v["card"]);
    // the rest are plain lists of named values, whatever the kind of item
    for kind in ["identity", "bankAccount", "driversLicense", "passport"] {
        details(&mut item, &v[kind]);
    }
    for f in list(v, "fields") {
        let shown = match f["type"].as_i64() {
            Some(1) => FieldKind::Concealed,
            // a link to the username or the password, which are there already
            Some(3) => continue,
            _ => FieldKind::Text,
        };
        let (label, value) = (text(f, "name"), all_text(&f["value"]));
        if export::TAGS.matches(label) {
            // Scrigno's own export: a second tag has no other place there
            let tags = value.split(export::TAG_SEPARATOR).filter(|t| !t.is_empty());
            item.tags.extend(tags.map(String::from));
            continue;
        }
        // a detail this kind of item has a place for, which the format does not
        let known = known::ALL.into_iter().find(|k| k.matches(label));
        let free = |f: &&mut Field| f.value.is_empty() && known.is_some_and(|k| k.matches(&f.label));
        match item.fields.iter_mut().find(free) {
            Some(f) => f.value = value,
            None => push(&mut item, label, value, shown),
        }
    }
    for p in list(login, "fido2Credentials") {
        // only a login signs in with one
        match passkey::read(p).filter(|_| item.category == Category::Login) {
            Some(p) => item.passkeys.push(p),
            None => left_out.passkeys += 1,
        }
    }
    item
}

fn card(item: &mut Item, card: &Value) {
    let Some(values) = card.as_object() else { return };
    let number = |key: &str| text(card, key).trim().parse::<i64>().ok();
    let expiry = number("expMonth").zip(number("expYear"));
    // "28" is 2028
    let expiry = expiry.and_then(|(m, y)| month_year(m, if (0..100).contains(&y) { 2000 + y } else { y }));
    for (key, value) in values {
        match known_field(key) {
            Some(known) => fill(item, known, all_text(value)),
            None if expiry.is_some() && matches!(key.as_str(), "expMonth" | "expYear") => {}
            None => push(item, &words(key), all_text(value), FieldKind::Text),
        }
    }
    if let Some(expiry) = expiry {
        fill(item, known::EXPIRY, expiry);
    }
}

fn details(item: &mut Item, of: &Value) {
    let Some(values) = of.as_object() else { return };
    const ADDRESS: [&str; 7] = [
        "address1", "address2", "address3", "postalCode", "city", "state", "country",
    ];
    let is_person = item.category == Category::Identity;
    if is_person {
        let part = |key: &str| text(of, key).to_string();
        let street = joined(["address1", "address2", "address3"].map(part).into_iter());
        address(
            item,
            Address {
                street,
                postal_code: part("postalCode"),
                city: part("city"),
                province: part("state"),
                country: part("country"),
            },
        );
    }
    for (key, value) in values {
        let value = all_text(value);
        if value.is_empty() || (is_person && ADDRESS.contains(&key.as_str())) {
            continue;
        }
        match known_field(key).filter(|_| is_person) {
            Some(known) => fill(item, known, value),
            None => {
                // numbers that open an account or stand for a person
                let secret = ["pin", "ssn", "accountNumber", "iban"].contains(&key.as_str());
                let shown = if secret { FieldKind::Concealed } else { FieldKind::Text };
                push(item, &words(key), value, shown);
            }
        }
    }
}

/// `licenseNumber` as a person writes it: "License number".
fn words(key: &str) -> String {
    let mut out = String::new();
    for (n, c) in key.chars().enumerate() {
        if n == 0 {
            out.extend(c.to_uppercase());
        } else if c.is_uppercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}
