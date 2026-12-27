//! Helpers the readers share to build an item out of loose values.

use super::LeftOut;
use crate::totp::Totp;
use crate::vault::{Category, Field, FieldKind, Item, Known, known};
use serde_json::Value;

/// The text at `key`, or nothing.
pub(super) fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// The list at `key`, or an empty one.
pub(super) fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}

/// Every bit of text inside a value of a kind we do not know, so that it is kept even if it is not understood.
pub(super) fn all_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(_) | Value::Number(_) => v.to_string(),
        Value::Array(a) => joined(a.iter().map(all_text)),
        Value::Object(o) => joined(o.values().map(all_text)),
    }
}

pub(super) fn joined(parts: impl Iterator<Item = String>) -> String {
    parts.filter(|p| !p.trim().is_empty()).collect::<Vec<_>>().join(", ")
}

/// A month and a year as the expiry fields hold them, when they make sense.
pub(super) fn month_year(month: i64, year: i64) -> Option<String> {
    ((1..=12).contains(&month) && (1000..=9999).contains(&year)).then(|| format!("{month:02}/{year}"))
}

/// Add a field, unless there is nothing in it.
pub(super) fn push(item: &mut Item, label: &str, value: String, kind: FieldKind) {
    if value.is_empty() {
        return;
    }
    let label = match label.trim() {
        "" => t!("Field", "Campo"),
        l => l,
    };
    item.fields.push(Field {
        label: label.into(),
        value,
        kind,
    });
}

/// Fill in a field the category has from the start; a second value for the same one becomes a field of its own.
pub(super) fn fill(item: &mut Item, field: Known, value: String) {
    match item.fields.iter_mut().find(|f| field.matches(&f.label)) {
        Some(f) if f.value.is_empty() => f.value = value,
        _ => push(item, field.label(), value, FieldKind::Text),
    }
}

/// Keep a one-time code: the first that can be read is the item's own, any other a hidden field.
pub(super) fn one_time(item: &mut Item, label: &str, secret: &str) {
    if item.otp.is_empty() && Totp::parse(secret).is_some() {
        item.otp = secret.trim().into();
    } else {
        push(item, label, secret.into(), FieldKind::Concealed);
    }
}

/// Turn the item into an SSH key, or leave it a note with the key hidden in it when the agent cannot use that kind.
pub(super) fn ssh_key(item: &mut Item, private: &str, left_out: &mut LeftOut) {
    if private.trim().is_empty() {
        return;
    }
    if item.ssh.is_none()
        && let Ok(data) = crate::ssh::keys::import(private, "", &item.title)
    {
        item.category = Category::SshKey;
        item.ssh = Some(data);
        return;
    }
    left_out.keys += 1;
    push(
        item,
        t!("Private key", "Chiave privata"),
        private.into(),
        FieldKind::Concealed,
    );
}

/// Set when the item was made and last changed. A moment that is missing or still to come counts as now: one in the
/// future would keep the item at the top of the lists for good.
pub(super) fn dates(item: &mut Item, created: Option<i64>, updated: Option<i64>) {
    item.created = past(created);
    item.updated = past(updated);
}

pub(super) fn past(t: Option<i64>) -> i64 {
    let now = crate::time::now();
    t.filter(|t| (0..=now).contains(t)).unwrap_or(now)
}

/// Keep the passwords the item had, the newest first as Scrigno lists them.
pub(super) fn old_passwords<'a>(item: &mut Item, old: impl Iterator<Item = (Option<i64>, &'a str)>) {
    item.password_history = old
        .filter(|(_, password)| !password.is_empty())
        .map(|(when, password)| (when.unwrap_or(0), password.into()))
        .collect();
    item.password_history.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
}

/// Nothing in the vault goes without a name.
pub(super) fn name(item: &mut Item, title: &str) {
    item.title = match title.trim() {
        "" => item
            .urls
            .iter()
            .find(|u| !u.is_empty())
            .cloned()
            .unwrap_or_else(|| t!("Imported item", "Elemento importato").into()),
        given => given.into(),
    };
}

/// An item of `category` with no address yet (a new login starts with an empty line for one).
pub(super) fn blank(category: Category) -> Item {
    let mut item = Item::new(category, "");
    item.urls.clear();
    item
}

/// The number, name and other details of a card or a person, by the name a manager gives them.
pub(super) fn known_field(id: &str) -> Option<Known> {
    Some(match id {
        "cardholder" | "cardholderName" => known::CARDHOLDER,
        "ccnum" | "number" => known::NUMBER,
        "expiry" => known::EXPIRY,
        "cvv" | "code" => known::SECURITY_CODE,
        "pin" => known::PIN,
        "firstname" | "firstName" => known::FIRST_NAME,
        "lastname" | "lastName" => known::LAST_NAME,
        "birthdate" => known::BIRTH_DATE,
        "email" => known::EMAIL,
        "defphone" | "phone" => known::PHONE,
        "address" => known::ADDRESS,
        "credential" => known::CREDENTIAL,
        "hostname" => known::HOST,
        _ => return None,
    })
}
