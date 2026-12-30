//! Leaving, or keeping a copy that does not need Scrigno: everything in the vault as one file.
//!
//! The file is Bitwarden's unencrypted JSON (`import::bitwarden` reads the same), because it is the one format that most other
//! password managers read and that has a place for the private keys of passkeys. What it has no place for goes into named
//! fields, so that nothing is lost on the way; the trash stays behind. Attached files have no place in it: when there are any,
//! it is the `data.json` of an archive that has them beside it. It holds every secret in plain text: the caller asks for the
//! master password first.

#[cfg(test)]
mod tests;

use crate::passkey;
use crate::time::{now, to_iso};
use crate::vault::{Attachment, Category, FieldKind, Item, Known, Passkey, VaultData, free_name, known};
use p256::pkcs8::EncodePrivateKey;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use std::io::{Cursor, Write};
use zeroize::Zeroizing;

/// The field for the tags an item has beside its folder: the format gives it one folder and no tags.
pub const TAGS: Known = Known { en: "Tags", it: "Tag" };
/// Between two tags in that field.
pub const TAG_SEPARATOR: &str = ", ";

pub struct Export {
    pub text: Zeroizing<String>,
    pub items: usize,
    pub passkeys: usize,
    /// Passkeys whose key cannot be read, and is not in the file.
    pub left_out: usize,
    /// The files attached, each with the folder it goes in: the identifier of its item in `text`.
    files: Vec<(String, Attachment)>,
}

impl Export {
    pub fn files(&self) -> usize {
        self.files.len()
    }

    /// The archive with the text and the files attached.
    pub fn archive(&self) -> Result<Zeroizing<Vec<u8>>, String> {
        self.zipped().map_err(|e| e.to_string())
    }

    fn zipped(&self) -> zip::result::ZipResult<Zeroizing<Vec<u8>>> {
        let options = zip::write::SimpleFileOptions::default();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("data.json", options)?;
        zip.write_all(self.text.as_bytes())?;
        let mut used = HashSet::new();
        for (folder, file) in &self.files {
            let name = free_name(&file.name, |n| used.insert(format!("{folder}/{}", n.to_lowercase())));
            zip.start_file(format!("{}{folder}/{name}", crate::import::BITWARDEN_FILES), options)?;
            zip.write_all(file.content.bytes())?;
        }
        Ok(Zeroizing::new(zip.finish()?.into_inner()))
    }
}

/// Every item that is not in the trash.
pub fn everything(data: &VaultData) -> Export {
    let kept: Vec<&Item> = data.items.iter().filter(|i| i.trashed_at.is_none()).collect();
    let folders: BTreeSet<String> = kept.iter().filter_map(|i| labels(i, data).into_iter().next()).collect();
    let folders: Vec<(String, String)> = folders.into_iter().map(|f| (crate::vault::new_id(), f)).collect();
    let mut passkeys = 0;
    let items: Vec<Value> = kept
        .iter()
        .map(|i| {
            let (value, with) = item(i, data, &folders);
            passkeys += with;
            value
        })
        .collect();
    let folders: Vec<Value> = folders.iter().map(|(id, f)| json!({ "id": id, "name": f })).collect();
    let all = json!({ "encrypted": false, "folders": folders, "items": items });
    Export {
        text: Zeroizing::new(format!("{all:#}")),
        items: items.len(),
        passkeys,
        left_out: kept.iter().map(|i| i.passkeys.len()).sum::<usize>() - passkeys,
        files: kept
            .iter()
            .flat_map(|i| i.attachments.iter().map(|a| (i.id.clone(), a.clone())))
            .collect(),
    }
}

/// Where an item belongs, the folder first: its vault, when there are more than one, then its tags.
fn labels(item: &Item, data: &VaultData) -> Vec<String> {
    let vault = data.vaults.iter().find(|v| v.id == item.vault);
    let vault = vault.filter(|_| data.vaults.len() > 1).map(|v| v.name.clone());
    let all = vault.into_iter().chain(item.tags.iter().cloned());
    all.filter(|l| !l.trim().is_empty()).collect()
}

/// The kinds of item of the format.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Login = 1,
    Note = 2,
    Card = 3,
    Identity = 4,
    SshKey = 5,
}

fn kind(item: &Item) -> Kind {
    match item.category {
        // only a login has a place for them
        _ if !item.passkeys.is_empty() => Kind::Login,
        Category::Login | Category::Password => Kind::Login,
        Category::CreditCard => Kind::Card,
        Category::Identity => Kind::Identity,
        Category::SshKey if item.ssh.is_some() => Kind::SshKey,
        Category::SshKey | Category::SecureNote | Category::ApiCredential => Kind::Note,
    }
}

/// An item, and how many passkeys are in it.
fn item(item: &Item, data: &VaultData, folders: &[(String, String)]) -> (Value, usize) {
    let kind = kind(item);
    let mut labels = labels(item, data).into_iter();
    let folder = labels.next();
    let folder = folders
        .iter()
        .find(|(_, f)| Some(f) == folder.as_ref())
        .map(|(id, _)| id);
    let mut rest = Fields::default();
    let mut out = json!({
        "id": item.id,
        "organizationId": null,
        "folderId": folder,
        "type": kind as u8,
        "reprompt": 0,
        "name": item.title,
        "notes": some(&item.notes),
        "favorite": item.favorite,
        "creationDate": moment(item.created),
        "revisionDate": moment(item.updated),
        "deletedDate": null,
        "archivedDate": item.archived.then(|| moment(item.updated)),
        "collectionIds": null,
    });
    if !item.password_history.is_empty() {
        let old = item.password_history.iter();
        out["passwordHistory"] = old
            .map(|(when, password)| json!({ "lastUsedDate": moment(*when), "password": password }))
            .collect();
    }
    if kind != Kind::Login {
        rest.push(t!("Username", "Nome utente"), &item.username, false);
        rest.push("Password", &item.password, true);
        rest.push(t!("One-time code", "Codice monouso"), &item.otp, true);
        for url in &item.urls {
            rest.push(t!("Website", "Sito"), url, false);
        }
    }
    let mut passkeys = 0;
    // which of the item's own fields have found a place
    let mut placed = vec![false; item.fields.len()];
    let mut place = |known: Known| {
        let at = item
            .fields
            .iter()
            .position(|f| known.matches(&f.label) && !f.value.is_empty())?;
        placed[at] = true;
        Some(item.fields[at].value.as_str())
    };
    match kind {
        Kind::Login => {
            let urls = item.urls.iter().filter(|u| !u.is_empty());
            let keys: Vec<Value> = in_order(&item.passkeys).filter_map(credential).collect();
            passkeys = keys.len();
            out["login"] = json!({
                "uris": urls.map(|u| json!({ "match": null, "uri": u })).collect::<Vec<_>>(),
                "username": some(&item.username),
                "password": some(&item.password),
                "totp": some(&item.otp),
                "fido2Credentials": keys,
            });
        }
        Kind::Note => out["secureNote"] = json!({ "type": 0 }),
        Kind::Card => {
            let (month, year) = match item.field(known::EXPIRY).as_deref().and_then(month_and_year) {
                Some((month, year)) => {
                    place(known::EXPIRY);
                    (Some(month), Some(year))
                }
                None => (None, None),
            };
            out["card"] = json!({
                "cardholderName": place(known::CARDHOLDER),
                "brand": null,
                "number": place(known::NUMBER),
                "expMonth": month,
                "expYear": year,
                "code": place(known::SECURITY_CODE),
            });
        }
        Kind::Identity => {
            // a program may take only a code here
            let country = item.field(known::COUNTRY).filter(|c| is_country_code(c));
            let country = country.and_then(|_| place(known::COUNTRY));
            out["identity"] = json!({
                "firstName": place(known::FIRST_NAME),
                "lastName": place(known::LAST_NAME),
                "address1": place(known::ADDRESS),
                "city": place(known::CITY),
                "state": place(known::PROVINCE),
                "postalCode": place(known::POSTAL_CODE),
                "country": country,
                "email": place(known::EMAIL),
                "phone": place(known::PHONE),
            });
        }
        Kind::SshKey => {
            if let Some(ssh) = &item.ssh {
                out["sshKey"] = json!({
                    "privateKey": ssh.private_key,
                    "publicKey": ssh.public_key,
                    "keyFingerprint": ssh.fingerprint,
                });
            }
        }
    }
    for (field, _) in item.fields.iter().zip(&placed).filter(|(_, placed)| !**placed) {
        rest.push(&field.label, &field.value, field.kind == FieldKind::Concealed);
    }
    rest.push(TAGS.label(), &labels.collect::<Vec<_>>().join(TAG_SEPARATOR), false);
    out["fields"] = rest.0.into();
    (out, passkeys)
}

/// Named values, text or hidden.
#[derive(Default)]
struct Fields(Vec<Value>);

impl Fields {
    fn push(&mut self, name: &str, value: &str, hidden: bool) {
        if !value.is_empty() {
            let field = json!({ "name": name, "value": value, "type": u8::from(hidden), "linkedId": null });
            self.0.push(field);
        }
    }
}

fn some(text: &str) -> Option<&str> {
    Some(text).filter(|t| !t.is_empty())
}

/// A program that reads the file may refuse all of it over one date it cannot hold.
fn moment(t: i64) -> String {
    to_iso(t.clamp(0, now()))
}

/// Two letters, as in ISO 3166-1.
fn is_country_code(text: &str) -> bool {
    text.len() == 2 && text.bytes().all(|b| b.is_ascii_alphabetic())
}

/// `04/2028` as the month and the year alone, unless something of what was written would be lost.
fn month_and_year(text: &str) -> Option<(String, String)> {
    let (month, year) = text.split_once('/')?;
    let (m, y) = (month.parse::<u8>().ok()?, year.parse::<u16>().ok()?);
    let same = format!("{m:02}/{y}") == text && (1..=12).contains(&m) && (1000..=9999).contains(&y);
    same.then(|| (m.to_string(), y.to_string()))
}

/// The one in use before those it took the place of: a program that keeps one passkey for each login takes the first.
fn in_order(passkeys: &[Passkey]) -> impl Iterator<Item = &Passkey> {
    let (old, new): (Vec<_>, Vec<_>) = passkeys.iter().partition(|p| p.replaced);
    new.into_iter().chain(old)
}

/// A passkey with its private key. `None` for one that could not sign in here either.
fn credential(p: &Passkey) -> Option<Value> {
    let key = Zeroizing::new(passkey::decode(&p.private_key)?);
    let key = p256::SecretKey::from_slice(&key).ok()?.to_pkcs8_der().ok()?;
    let id = passkey::decode(&p.id)?;
    let id = match uuid::Uuid::from_slice(&id) {
        Ok(uuid) => uuid.to_string(),
        Err(_) => format!("b64.{}", p.id),
    };
    Some(json!({
        "credentialId": id,
        "keyType": "public-key",
        "keyAlgorithm": "ECDSA",
        "keyCurve": "P-256",
        "keyValue": passkey::encode(key.as_bytes()),
        "rpId": p.rp_id,
        "userHandle": p.user_handle,
        "userName": p.user_name,
        "counter": "0",
        "rpName": p.rp_id,
        "userDisplayName": p.display_name,
        "discoverable": "true",
        "creationDate": moment(p.created),
    }))
}
