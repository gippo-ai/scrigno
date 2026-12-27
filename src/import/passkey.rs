//! A passkey in Bitwarden's JSON export (`login.fido2Credentials`): the one format that carries the private key.
//!
//! The fields are those of `Fido2CredentialExport` in Bitwarden's published source. What Scrigno could not sign in with is
//! refused here, so that the person hears of it before they give up the other program:
//! - a key that is not on P-256;
//! - a count of signatures. Scrigno states none, and a site that remembers one would take it for a copied key
//!   (WebAuthn Level 3, section 6.1.1).

use super::item::{all_text, past, text};
use crate::browser::address::Address;
use crate::passkey::{MAX_HANDLE, MAX_ID, MAX_NAME, bytes, decode, encode, rp};
use crate::textsafe;
use crate::time::parse_iso;
use crate::vault::Passkey;
use p256::pkcs8::DecodePrivateKey;
use serde_json::Value;
use zeroize::Zeroizing;

pub(super) fn read(v: &Value) -> Option<Passkey> {
    if all_text(&v["counter"]) != "0" {
        return None;
    }
    let rp_id = text(v, "rpId");
    // the rule a request goes through: one that no page could name would never be used
    Address::page(&format!("https://{rp_id}")).filter(|page| rp::allowed(rp_id, page))?;
    let key = Zeroizing::new(decode(text(v, "keyValue"))?);
    let key = p256::SecretKey::from_pkcs8_der(&key).ok()?;
    let name = |key: &str| textsafe::short(text(v, key).trim(), MAX_NAME);
    Some(Passkey {
        id: id(text(v, "credentialId"))?,
        rp_id: rp_id.into(),
        user_handle: bytes(text(v, "userHandle"), MAX_HANDLE)?,
        user_name: name("userName"),
        display_name: name("userDisplayName"),
        private_key: encode(&Zeroizing::new(key.to_bytes())),
        created: past(parse_iso(text(v, "creationDate"))),
        replaced: false,
    })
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
