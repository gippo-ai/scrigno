//! 1Password's unencrypted export, 1PUX: an archive whose `export.data` is JSON, accounts holding vaults holding items.
//! The format is described at <https://support.1password.com/1pux-format/>.

use super::files::{Files, attach};
use super::item::{
    Address, address, all_text, blank, dates, fill, joined, known_field, list, month_year, name, old_passwords,
    one_time, push, ssh_key, text,
};
use super::{Found, Group, LeftOut, Source, unreadable};
use crate::vault::{Category, FieldKind, Item};
use serde_json::Value;
use std::collections::HashMap;

pub(super) fn read(json: &str, mut files: Files) -> Result<Found, String> {
    let data: Value = serde_json::from_str(json).map_err(|_| unreadable())?;
    if !data["accounts"].is_array() {
        return Err(unreadable());
    }
    let mut left_out = LeftOut::default();
    let vaults = || list(&data, "accounts").iter().flat_map(|a| list(a, "vaults"));
    // an item can point at another one: it is shown by its name, since its identifier means nothing here
    let names: HashMap<&str, &str> = vaults()
        .flat_map(|v| list(v, "items"))
        .map(|i| (text(i, "uuid"), text(&i["overview"], "title")))
        .collect();
    let groups = vaults()
        .map(|v| Group {
            name: text(&v["attrs"], "name").trim().into(),
            items: list(v, "items")
                .iter()
                .map(|i| item(i, &names, &mut files, &mut left_out))
                .collect(),
        })
        .collect();
    Ok(Found {
        source: Source::OnePassword,
        groups,
        left_out,
    })
}

/// The kinds of item 1Password has, by number; those with no match here become notes that keep every field.
fn category(code: &str) -> Category {
    match code {
        // a login, and the things one signs in to: database, router, server, email account
        "001" | "102" | "109" | "110" | "111" => Category::Login,
        "002" => Category::CreditCard,
        "004" => Category::Identity,
        "005" => Category::Password,
        "112" => Category::ApiCredential,
        _ => Category::SecureNote,
    }
}

fn item(v: &Value, names: &HashMap<&str, &str>, files: &mut Files, left_out: &mut LeftOut) -> Item {
    let (overview, details) = (&v["overview"], &v["details"]);
    let mut item = blank(category(text(v, "categoryUuid")));
    let urls = list(overview, "urls").iter().map(|u| text(u, "url"));
    for url in urls.chain([text(overview, "url")]) {
        if !url.is_empty() && !item.urls.iter().any(|u| u == url) {
            item.urls.push(url.into());
        }
    }
    name(&mut item, text(overview, "title"));
    item.tags = list(overview, "tags")
        .iter()
        .filter_map(Value::as_str)
        .map(Into::into)
        .collect();
    item.notes = text(details, "notesPlain").into();
    item.password = text(details, "password").into();
    item.favorite = v["favIndex"].as_i64().unwrap_or(0) != 0;
    item.archived = text(v, "state") == "archived";
    dates(&mut item, v["createdAt"].as_i64(), v["updatedAt"].as_i64());
    let old = list(details, "passwordHistory").iter();
    old_passwords(&mut item, old.map(|o| (o["time"].as_i64(), text(o, "value"))));
    for f in list(details, "loginFields") {
        login_field(&mut item, f);
    }
    for f in list(details, "sections").iter().flat_map(|s| list(s, "fields")) {
        if f["value"]["file"].is_null() {
            field(&mut item, f, names, left_out);
        } else {
            left_out.files += document(&mut item, &f["value"]["file"], files);
        }
    }
    if details["documentAttributes"].is_object() {
        left_out.files += document(&mut item, &details["documentAttributes"], files);
    }
    left_out.passkeys += usize::from(details["passkey"].is_object());
    item
}

/// Attach a file the item names: in the archive it is called by its identifier, then its name. Returns how many are left out.
fn document(item: &mut Item, v: &Value, files: &mut Files) -> usize {
    let id = text(v, "documentId");
    let found = if id.is_empty() {
        vec![]
    } else {
        files.take(&format!("files/{id}__"))
    };
    if found.is_empty() {
        return 1;
    }
    let name = Some(text(v, "fileName")).filter(|n| !n.is_empty());
    attach(&mut item.attachments, found, name)
}

/// What the browser saved from a page's form.
fn login_field(item: &mut Item, f: &Value) {
    let value = text(f, "value");
    match (text(f, "designation"), text(f, "fieldType")) {
        ("username", _) if item.username.is_empty() => item.username = value.into(),
        ("password", _) if item.password.is_empty() => item.password = value.into(),
        // ticks and buttons of the page
        (_, "C" | "B" | "I" | "S" | "R") => {}
        (_, "P") => push(item, text(f, "name"), value.into(), FieldKind::Concealed),
        _ => push(item, text(f, "name"), value.into(), FieldKind::Text),
    }
}

fn field(item: &mut Item, f: &Value, names: &HashMap<&str, &str>, left_out: &mut LeftOut) {
    let (id, title) = (text(f, "id"), text(f, "title"));
    // the value is an object with one entry, whose name is its kind
    let Some((kind, v)) = f["value"].as_object().and_then(|o| o.iter().next()) else {
        return;
    };
    let (value, shown) = match kind.as_str() {
        "totp" => return one_time(item, title, v.as_str().unwrap_or("")),
        "sshKey" => return ssh_key(item, text(v, "privateKey"), left_out),
        "concealed" | "creditCardNumber" => (all_text(v), FieldKind::Concealed),
        "email" if v.is_object() => (text(v, "email_address").into(), FieldKind::Email),
        "email" => (all_text(v), FieldKind::Email),
        "phone" => (all_text(v), FieldKind::Phone),
        "url" => (all_text(v), FieldKind::Url),
        "date" => (
            v.as_i64().map(crate::time::fmt_date).unwrap_or_default(),
            FieldKind::Text,
        ),
        // 202801 is January 2028
        "monthYear" => {
            let n = v.as_i64().unwrap_or(0);
            (month_year(n % 100, n / 100).unwrap_or_default(), FieldKind::MonthYear)
        }
        "address" if v.is_object() && item.category == Category::Identity && id == "address" => {
            let part = |key: &str| text(v, key).to_string();
            let parts = Address {
                street: part("street"),
                postal_code: part("zip"),
                city: part("city"),
                province: part("state"),
                country: part("country"),
            };
            return address(item, parts);
        }
        "address" if v.is_object() => {
            let town = [text(v, "zip"), text(v, "city")].join(" ").trim().to_string();
            let lines = [
                text(v, "street").into(),
                town,
                text(v, "state").into(),
                text(v, "country").into(),
            ];
            (joined(lines.into_iter()), FieldKind::Text)
        }
        "reference" => {
            let to = v.as_str().unwrap_or("");
            (names.get(to).copied().unwrap_or("").into(), FieldKind::Text)
        }
        _ => (all_text(v), FieldKind::Text),
    };
    if value.is_empty() {
        return;
    }
    let signs_in = matches!(item.category, Category::Login | Category::ApiCredential);
    match (item.category, id) {
        (_, "username" | "pop_username") if signs_in && item.username.is_empty() => item.username = value,
        (_, "password" | "pop_password") if signs_in && item.password.is_empty() => item.password = value,
        (Category::Login, "url") => item.urls.push(value),
        (Category::CreditCard | Category::Identity | Category::ApiCredential, _) => match known_field(id) {
            Some(known) => fill(item, known, value),
            None => push(item, title, value, shown),
        },
        _ => push(item, title, value, shown),
    }
}
