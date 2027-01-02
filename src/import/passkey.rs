//! Passkeys that come with their private key: in Bitwarden's JSON export (`login.fido2Credentials`), with the fields of
//! `Fido2CredentialExport` in its published source, and in a KeePass database, where KeePassXC keeps one in named values
//! (`KPEX_PASSKEY_…`).
//!
//! What Scrigno could not sign in with is
//! refused here, so that the person hears of it before they give up the other program:
//! - a key that is not on P-256;
//! - a count of signatures. Scrigno states none, and a site that remembers one would take it for a copied key
//!   (WebAuthn Level 3, section 6.1.1).

use super::item::{all_text, past, text};
use super::keepass::Value as Named;
use crate::browser::address::Address;
use crate::passkey::{MAX_HANDLE, MAX_ID, MAX_NAME, bytes, decode, encode, rp};
use crate::textsafe;
use crate::time::parse_iso;
use crate::vault::Passkey;
use p256::pkcs8::DecodePrivateKey;
use serde_json::Value;
use zeroize::Zeroizing;

/// What makes one, as it was written.
struct Parts<'a> {
    id: Option<String>,
    rp_id: &'a str,
    user_handle: &'a str,
    user_name: &'a str,
    display_name: &'a str,
    /// PKCS #8.
    key: Zeroizing<Vec<u8>>,
    created: Option<i64>,
}

impl Parts<'_> {
    fn passkey(self) -> Option<Passkey> {
        // the rule a request goes through: one that no page could name would never be used
        Address::page(&format!("https://{}", self.rp_id)).filter(|page| rp::allowed(self.rp_id, page))?;
        let key = p256::SecretKey::from_pkcs8_der(&self.key).ok()?;
        let name = |name: &str| textsafe::short(name.trim(), MAX_NAME);
        Some(Passkey {
            id: self.id?,
            rp_id: self.rp_id.into(),
            user_handle: bytes(self.user_handle, MAX_HANDLE)?,
            user_name: name(self.user_name),
            display_name: name(self.display_name),
            private_key: encode(&Zeroizing::new(key.to_bytes())),
            created: past(self.created),
            replaced: false,
        })
    }
}

pub(super) fn read(v: &Value) -> Option<Passkey> {
    if all_text(&v["counter"]) != "0" {
        return None;
    }
    let parts = Parts {
        id: id(text(v, "credentialId")),
        rp_id: text(v, "rpId"),
        user_handle: text(v, "userHandle"),
        user_name: text(v, "userName"),
        display_name: text(v, "userDisplayName"),
        key: Zeroizing::new(decode(text(v, "keyValue"))?),
        created: parse_iso(text(v, "creationDate")),
    };
    parts.passkey()
}

/// The one of an entry of KeePassXC, taken out of its values. `Some(None)` if there is one that could not sign in. That program
/// counts no signatures.
pub(super) fn from_keepass(values: &mut Vec<Named>, created: Option<i64>) -> Option<Option<Passkey>> {
    let mine: Vec<Named> = values.extract_if(.., |v| v.key.starts_with("KPEX_PASSKEY_")).collect();
    if mine.is_empty() {
        return None;
    }
    let get = |key: &str| {
        let value = mine.iter().find(|v| v.key.strip_prefix("KPEX_PASSKEY_") == Some(key));
        value.map_or("", |v| v.text.as_str())
    };
    // the name it had at first
    let id = Some(get("CREDENTIAL_ID")).filter(|id| !id.is_empty());
    let parts = |key| Parts {
        id: bytes(id.unwrap_or_else(|| get("GENERATED_USER_ID")), MAX_ID),
        rp_id: get("RELYING_PARTY"),
        user_handle: get("USER_HANDLE"),
        user_name: get("USERNAME"),
        display_name: "",
        key,
        created,
    };
    Some(pem(get("PRIVATE_KEY_PEM")).and_then(|key| parts(key).passkey()))
}

/// What is between the two lines of a PEM file with a private key.
fn pem(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let (_, rest) = text.split_once("-----BEGIN PRIVATE KEY-----")?;
    let (inside, _) = rest.split_once("-----END PRIVATE KEY-----")?;
    let inside = Zeroizing::new(inside.split_whitespace().collect::<String>());
    STANDARD.decode(&*inside).ok().map(Zeroizing::new)
}

/// The identifier as the site knows it. Bitwarden writes its own as a UUID, which stands for 16 bytes, and one that came
/// from elsewhere as `b64.` and base64url.
fn id(text: &str) -> Option<String> {
    match text.strip_prefix("b64.") {
        Some(b64) => bytes(b64, MAX_ID),
        // the form with hyphens only: the other ways to write a UUID are not used here
        None if text.len() == 36 => uuid::Uuid::try_parse(text).ok().map(|u| encode(u.as_bytes())),
        None => None,
    }
}
