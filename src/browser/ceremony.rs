//! What a site asks of a passkey, as the extension passes it on, and the answer.
//!
//! All of it was chosen by the page, except the page's origin, which travels beside it. `Asked::check` turns it into a
//! `Ceremony`, whose site the page is known to be allowed to name and whose names are fit to be shown and kept.

use super::address::Address;
use crate::hub::wire::Code;
use crate::passkey::{ES256, decode, encode, rp};
use crate::textsafe;
use serde::{Deserialize, Serialize};

/// The longest challenge taken, in bytes. The specification asks for 16 or more; sites send 32 or 64.
const MAX_CHALLENGE: usize = 1024;
/// The specification's own limits, in bytes.
const MAX_HANDLE: usize = 64;
const MAX_ID: usize = 1023;
/// How much of a name is kept, in characters.
const MAX_NAME: usize = 120;

/// How much the site wants to know that it is the right person, in WebAuthn's words. A site that says nothing prefers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verify {
    Required,
    #[default]
    Preferred,
    Discouraged,
}

/// Binary values are base64url text.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Asked {
    /// Nothing yet: would a request be heard?
    Ready,
    Create {
        challenge: String,
        /// The site, when the page names one: otherwise the page's own host.
        #[serde(default)]
        rp_id: Option<String>,
        user_handle: String,
        #[serde(default)]
        user_name: String,
        #[serde(default)]
        display_name: String,
        /// The algorithms the site takes, as COSE numbers. None given means the usual ones.
        #[serde(default)]
        algorithms: Vec<i64>,
        /// Passkeys the account has already.
        #[serde(default)]
        exclude: Vec<String>,
        #[serde(default)]
        verify: Verify,
    },
    Get {
        challenge: String,
        #[serde(default)]
        rp_id: Option<String>,
        /// The passkeys that will do; none given means any of the site's.
        #[serde(default)]
        allow: Vec<String>,
        #[serde(default)]
        verify: Verify,
    },
}

/// A request that may be put to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ceremony {
    pub rp_id: String,
    pub challenge: Vec<u8>,
    /// Whether the person has to type the master password, or may.
    pub verify: Verify,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Create {
        user_handle: String,
        user_name: String,
        display_name: String,
        exclude: Vec<String>,
    },
    Get {
        allow: Vec<String>,
    },
}

/// What the page is given: base64url text. Nothing in it is a secret: a signature is good for one challenge.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, zeroize::Zeroize)]
pub struct Made {
    pub id: String,
    pub client_data: String,
    pub authenticator_data: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attestation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_handle: Option<String>,
}

/// `text` as it is written when read and written again, if it stands for 1 to `max` bytes.
fn bytes(text: &str, max: usize) -> Option<String> {
    decode(text)
        .filter(|b| (1..=max).contains(&b.len()))
        .map(|b| encode(&b))
}

fn ids(list: &[String]) -> Option<Vec<String>> {
    list.iter().map(|id| bytes(id, MAX_ID)).collect()
}

impl Asked {
    /// The request as a ceremony on `page`; `None` for [`Asked::Ready`], which asks for nothing. `NotFound` is for what
    /// is well formed but not for Scrigno: the browser then answers in its place.
    pub fn check(self, page: &Address) -> Result<Option<Ceremony>, Code> {
        let (challenge, rp_id, verify, kind) = match self {
            Asked::Ready => return Ok(None),
            Asked::Create {
                challenge,
                rp_id,
                user_handle,
                user_name,
                display_name,
                algorithms,
                exclude,
                verify,
            } => {
                if !algorithms.is_empty() && !algorithms.contains(&ES256) {
                    return Err(Code::NotFound);
                }
                let kind = Kind::Create {
                    user_handle: bytes(&user_handle, MAX_HANDLE).ok_or(Code::BadRequest)?,
                    user_name: textsafe::short(user_name.trim(), MAX_NAME),
                    display_name: textsafe::short(display_name.trim(), MAX_NAME),
                    exclude: ids(&exclude).ok_or(Code::BadRequest)?,
                };
                (challenge, rp_id, verify, kind)
            }
            Asked::Get {
                challenge,
                rp_id,
                allow,
                verify,
            } => {
                let allow = ids(&allow).ok_or(Code::BadRequest)?;
                (challenge, rp_id, verify, Kind::Get { allow })
            }
        };
        let challenge = decode(&challenge)
            .filter(|c| (1..=MAX_CHALLENGE).contains(&c.len()))
            .ok_or(Code::BadRequest)?;
        let rp_id = rp_id.unwrap_or_else(|| page.host().to_string());
        if !rp::allowed(&rp_id, page) {
            return Err(Code::NotFound);
        }
        Ok(Some(Ceremony {
            rp_id,
            challenge,
            verify,
            kind,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(page: &str, text: &str) -> Result<Option<Ceremony>, Code> {
        let asked: Asked = serde_json::from_str(text).map_err(|_| Code::BadRequest)?;
        asked.check(&Address::page(page).unwrap())
    }

    const PAGE: &str = "https://login.example.com";

    #[test]
    fn a_request_becomes_a_ceremony_of_a_site_the_page_may_name() {
        let c = check(
            PAGE,
            r#"{"kind":"get","challenge":"AQID","rp_id":"example.com","allow":["AAA"]}"#,
        );
        let c = c.unwrap().unwrap();
        assert_eq!(
            (c.rp_id.as_str(), &c.challenge[..], c.verify),
            ("example.com", &[1, 2, 3][..], Verify::Preferred)
        );
        assert_eq!(
            c.kind,
            Kind::Get {
                allow: vec!["AAA".into()]
            }
        );
        let c = check(PAGE, r#"{"kind":"get","challenge":"AQID"}"#).unwrap().unwrap();
        assert_eq!(c.rp_id, "login.example.com", "the page's own host when it names none");
        assert_eq!(check(PAGE, r#"{"kind":"ready"}"#), Ok(None));
    }

    #[test]
    fn what_is_not_for_scrigno_is_told_from_what_is_malformed() {
        for (page, text, code) in [
            (
                PAGE,
                r#"{"kind":"get","challenge":"AQID","rp_id":"example.org"}"#,
                Code::NotFound,
            ),
            (
                PAGE,
                r#"{"kind":"get","challenge":"AQID","rp_id":"com"}"#,
                Code::NotFound,
            ),
            (
                "http://example.com",
                r#"{"kind":"get","challenge":"AQID"}"#,
                Code::NotFound,
            ),
            (
                PAGE,
                r#"{"kind":"create","challenge":"AQID","user_handle":"AA","algorithms":[-257]}"#,
                Code::NotFound,
            ),
            (
                PAGE,
                r#"{"kind":"create","challenge":"AQID","user_handle":""}"#,
                Code::BadRequest,
            ),
            (PAGE, r#"{"kind":"create","challenge":"AQID"}"#, Code::BadRequest),
            (PAGE, r#"{"kind":"get","challenge":""}"#, Code::BadRequest),
            (PAGE, r#"{"kind":"get","challenge":"not base64!"}"#, Code::BadRequest),
            (
                PAGE,
                r#"{"kind":"get","challenge":"AQID","allow":[""]}"#,
                Code::BadRequest,
            ),
            (PAGE, r#"{"kind":"other","challenge":"AQID"}"#, Code::BadRequest),
        ] {
            assert_eq!(check(page, text), Err(code), "{text} on {page}");
        }
        let long = encode(&[7; MAX_HANDLE + 1]);
        let text = format!(r#"{{"kind":"create","challenge":"AQID","user_handle":"{long}"}}"#);
        assert_eq!(check(PAGE, &text), Err(Code::BadRequest));
    }

    #[test]
    fn the_names_a_site_gives_are_fit_to_be_shown() {
        let name = "a\\u202eb".to_string() + &"x".repeat(5000);
        let text = format!(r#"{{"kind":"create","challenge":"AQID","user_handle":"AA","user_name":"{name}"}}"#);
        let Kind::Create { user_name, .. } = check(PAGE, &text).unwrap().unwrap().kind else {
            panic!("a creation");
        };
        assert!(user_name.starts_with("a\u{fffd}bx") && user_name.chars().count() < MAX_NAME + 40);
    }

    mod hostile_input {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn anything_can_be_asked_without_a_panic(
                a in ".{0,30}", b in "[A-Za-z0-9_-]{0,90}", rp_id in proptest::option::of(".{0,20}"), n in any::<i64>(),
            ) {
                let page = Address::page(PAGE).unwrap();
                let create = Asked::Create {
                    challenge: b.clone(), rp_id: rp_id.clone(), user_handle: b.clone(), user_name: a.clone(),
                    display_name: a.clone(), algorithms: vec![n, ES256], exclude: vec![b.clone()], verify: Verify::Required,
                };
                let get = Asked::Get { challenge: b, rp_id, allow: vec![a], verify: Verify::Discouraged };
                for asked in [create, get] {
                    if let Ok(Some(c)) = asked.check(&page) {
                        prop_assert!(PAGE.ends_with(&c.rp_id) && !c.challenge.is_empty());
                    }
                }
            }
        }
    }
}
