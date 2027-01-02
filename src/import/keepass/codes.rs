//! One-time codes. KeePass has no field of its own for them, so each program writes them in named values, in its own way:
//! KeePassXC an address (`otp`), or a secret and its settings (`TOTP Seed`, `TOTP Settings`); the KeeOtp plug-in a query
//! (`otp`); KeePass several values (`TimeOtp-…`, <https://keepass.info/help/base/placeholders.html#otp>).

use super::entry::Value;
use crate::totp::{Totp, url_decode};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use data_encoding::{BASE32_NOPAD, HEXUPPER_PERMISSIVE as HEX};

/// Take the code out of the values. One that Scrigno would get wrong stays there: Steam's, one that counts, one of ten digits.
pub(super) fn take(values: &mut Vec<Value>, title: &str) -> Option<String> {
    let get = |key: &str| values.iter().find(|v| v.key == key).map(|v| v.text.as_str());
    let (code, used) = address(get("otp").unwrap_or(""))
        .map(|code| (code, &["otp"][..]))
        .or_else(|| Some((query(get("otp")?)?.address(title)?, &["otp"][..])))
        .or_else(|| {
            let code = seed(get("TOTP Seed")?, get("TOTP Settings").unwrap_or(""))?;
            Some((code.address(title)?, &["TOTP Seed", "TOTP Settings"][..]))
        })
        .or_else(|| Some((named(&get)?.address(title)?, &NAMED[..])))?;
    values.retain(|v| !used.contains(&v.key.as_str()));
    Some(code)
}

/// Whether a value is the secret of a code, which is never shown in the open, whatever the file says of it.
pub(super) fn is_secret(key: &str) -> bool {
    let parts = ["TimeOtp-Secret", "HmacOtp-Secret"];
    ["otp", "TOTP Seed"].contains(&key) || parts.iter().any(|p| key.starts_with(p))
}

/// A code put together from its parts.
struct Code {
    /// In base32.
    secret: String,
    digits: Option<u32>,
    period: Option<u64>,
    hash: &'static str,
}

/// A number that is missing is the usual one; one that cannot be read is no number.
fn number<T: std::str::FromStr>(text: Option<&str>, usual: T) -> Option<T> {
    match text.map(str::trim) {
        None | Some("") => Some(usual),
        Some(text) => text.parse().ok(),
    }
}

fn hash(name: &str) -> Option<&'static str> {
    let name: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    let name = name.to_ascii_uppercase();
    match name.strip_prefix("HMAC").unwrap_or(&name) {
        "" | "SHA1" => Some("SHA1"),
        "SHA256" => Some("SHA256"),
        "SHA512" => Some("SHA512"),
        _ => None,
    }
}

impl Code {
    /// As an address. Nothing for a code Scrigno does not make.
    fn address(self, title: &str) -> Option<String> {
        let (digits, period) = (self.digits?, self.period?);
        let secret: String = self
            .secret
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '=')
            .collect();
        let name: String = title.bytes().map(escaped).collect();
        let hash = self.hash;
        address(&format!(
            "otpauth://totp/{name}?secret={secret}&algorithm={hash}&digits={digits}&period={period}"
        ))
    }
}

fn escaped(b: u8) -> String {
    if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
        char::from(b).into()
    } else {
        format!("%{b:02X}")
    }
}

/// `text`, if it is an address whose every part Scrigno follows: what it does not know it would take for the usual.
fn address(text: &str) -> Option<String> {
    let text = text.trim();
    let (_, query) = text.strip_prefix("otpauth://totp/")?.split_once('?')?;
    for (key, value) in pairs(query) {
        let fits = match key.as_str() {
            "digits" => value.parse().is_ok_and(|d: u32| (1..=8).contains(&d)),
            "period" => value.parse().is_ok_and(|p: u64| (1..=600).contains(&p)),
            "algorithm" => hash(&value).is_some(),
            "encoder" => false,
            _ => true,
        };
        if !fits {
            return None;
        }
    }
    Totp::parse(text).map(|_| text.into())
}

fn pairs(query: &str) -> impl Iterator<Item = (String, String)> {
    query.split('&').filter_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        Some((key.to_lowercase(), url_decode(value)))
    })
}

/// KeeOtp: `key=…&size=6&step=30&type=Totp&otpHashMode=Sha1`.
fn query(text: &str) -> Option<Code> {
    let all: Vec<_> = pairs(text.trim()).collect();
    let get = |key: &str| all.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    if get("type").is_some_and(|t| !t.eq_ignore_ascii_case("totp")) {
        return None;
    }
    Some(Code {
        secret: get("key")?.into(),
        digits: number(get("size"), 6),
        period: number(get("step"), 30),
        hash: hash(get("otphashmode").unwrap_or(""))?,
    })
}

/// A secret, and `30;6`: the seconds and the digits. Steam's has an `S` for the digits.
fn seed(secret: &str, settings: &str) -> Option<Code> {
    let mut parts = settings.split(';');
    Some(Code {
        secret: secret.into(),
        period: number(parts.next(), 30),
        digits: number(parts.next(), 6),
        hash: "SHA1",
    })
}

const NAMED: [&str; 7] = [
    "TimeOtp-Secret",
    "TimeOtp-Secret-Hex",
    "TimeOtp-Secret-Base32",
    "TimeOtp-Secret-Base64",
    "TimeOtp-Length",
    "TimeOtp-Period",
    "TimeOtp-Algorithm",
];

fn named<'a>(get: &impl Fn(&str) -> Option<&'a str>) -> Option<Code> {
    let [text, hex, base32, base64, digits, period, algorithm] = NAMED.map(get);
    let clean = |s: &str| s.split_whitespace().collect::<String>();
    let secret = if let Some(text) = text {
        BASE32_NOPAD.encode(text.as_bytes())
    } else if let Some(hex) = hex {
        BASE32_NOPAD.encode(&HEX.decode(clean(hex).as_bytes()).ok()?)
    } else if let Some(base32) = base32 {
        base32.into()
    } else {
        BASE32_NOPAD.encode(&B64.decode(clean(base64?)).ok()?)
    };
    Some(Code {
        secret,
        digits: number(digits, 6),
        period: number(period, 30),
        hash: hash(algorithm.unwrap_or(""))?,
    })
}
