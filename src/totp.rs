//! One-time passwords (RFC 6238). Defaults are the RFC's and every authenticator's: 6 digits, 30 s, SHA-1.

use hmac::{Hmac, KeyInit, Mac};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Algo {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

#[derive(Clone, Debug, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct Totp {
    pub secret: Vec<u8>,
    #[zeroize(skip)]
    pub digits: u32,
    #[zeroize(skip)]
    pub period: u64,
    #[zeroize(skip)]
    pub algo: Algo,
    pub issuer: String,
    pub account: String,
}

fn decode_b32(s: &str) -> Option<Vec<u8>> {
    let clean: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
        .collect::<String>()
        .to_uppercase();
    if clean.is_empty() {
        return None;
    }
    let mut spec = data_encoding::Specification::new();
    spec.symbols.push_str("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567");
    let enc = spec.encoding().ok()?;
    let mut padded = clean.clone();
    while !padded.len().is_multiple_of(8) {
        padded.push('=');
    }
    enc.decode(clean.as_bytes())
        .ok()
        .or_else(|| data_encoding::BASE32.decode(padded.as_bytes()).ok())
}

/// `s` with its `%` escapes and `+` read, as in a query.
pub(crate) fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        // bytes, never `&s[..]`: the two characters after `%` may be part of a multibyte character
        if b[i] == b'%'
            && let Some(hex) = b.get(i + 1..i + 3)
            && hex.iter().all(u8::is_ascii_hexdigit)
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(hex).unwrap_or("zz"), 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Totp {
    /// Accepts an otpauth://totp/... address or a bare base32 secret.
    pub fn parse(input: &str) -> Option<Totp> {
        let input = input.trim();
        let mut t = Totp {
            secret: vec![],
            digits: 6,
            period: 30,
            algo: Algo::Sha1,
            issuer: String::new(),
            account: String::new(),
        };
        if let Some(rest) = input.strip_prefix("otpauth://totp/") {
            let (label, query) = rest.split_once('?').unwrap_or((rest, ""));
            let label = url_decode(label);
            if let Some((iss, acc)) = label.split_once(':') {
                t.issuer = iss.trim().into();
                t.account = acc.trim().into();
            } else {
                t.account = label;
            }
            for kv in query.split('&') {
                let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
                let v = url_decode(v);
                match k.to_lowercase().as_str() {
                    "secret" => t.secret = decode_b32(&v)?,
                    "digits" => t.digits = v.parse().ok().filter(|d| (1..=8).contains(d)).unwrap_or(6),
                    "period" => t.period = v.parse().ok().filter(|p| *p > 0 && *p <= 600).unwrap_or(30),
                    "issuer" => t.issuer = v,
                    "algorithm" => {
                        t.algo = match v.to_uppercase().as_str() {
                            "SHA256" => Algo::Sha256,
                            "SHA384" => Algo::Sha384,
                            "SHA512" => Algo::Sha512,
                            _ => Algo::Sha1,
                        }
                    }
                    _ => {}
                }
            }
        } else {
            t.secret = decode_b32(input)?;
        }
        if t.secret.is_empty() { None } else { Some(t) }
    }

    pub fn code_at(&self, unix: u64) -> String {
        let counter = (unix / self.period).to_be_bytes();
        let h: Vec<u8> = match self.algo {
            Algo::Sha1 => {
                let mut m = Hmac::<sha1::Sha1>::new_from_slice(&self.secret).unwrap();
                m.update(&counter);
                m.finalize().into_bytes().to_vec()
            }
            Algo::Sha256 => {
                let mut m = Hmac::<sha2::Sha256>::new_from_slice(&self.secret).unwrap();
                m.update(&counter);
                m.finalize().into_bytes().to_vec()
            }
            Algo::Sha384 => {
                let mut m = Hmac::<sha2::Sha384>::new_from_slice(&self.secret).unwrap();
                m.update(&counter);
                m.finalize().into_bytes().to_vec()
            }
            Algo::Sha512 => {
                let mut m = Hmac::<sha2::Sha512>::new_from_slice(&self.secret).unwrap();
                m.update(&counter);
                m.finalize().into_bytes().to_vec()
            }
        };
        let off = (h[h.len() - 1] & 0x0f) as usize;
        let bin = ((h[off] as u32 & 0x7f) << 24)
            | ((h[off + 1] as u32) << 16)
            | ((h[off + 2] as u32) << 8)
            | h[off + 3] as u32;
        let code = bin % 10u32.pow(self.digits);
        format!("{:0width$}", code, width = self.digits as usize)
    }

    pub fn now(&self) -> (String, u64) {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        (self.code_at(t), self.period - (t % self.period))
    }
}

/// "123 456" grouping as shown in the item view.
pub fn group(code: &str) -> String {
    let h = code.len() / 2;
    format!("{} {}", &code[..h], &code[h..])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rfc6238() {
        // RFC 6238 test vector, SHA1, secret "12345678901234567890"
        let t = Totp {
            secret: b"12345678901234567890".to_vec(),
            digits: 8,
            period: 30,
            algo: Algo::Sha1,
            issuer: String::new(),
            account: String::new(),
        };
        assert_eq!(t.code_at(59), "94287082");
        assert_eq!(t.code_at(1111111109), "07081804");
        let p = Totp::parse("otpauth://totp/Ex:alice?secret=JBSWY3DPEHPK3PXP&issuer=Ex").unwrap();
        assert_eq!(p.issuer, "Ex");
        assert_eq!(p.digits, 6);
    }

    #[test]
    fn every_hash_gives_the_published_codes() {
        // RFC 6238 appendix B (SHA-1, SHA-256, SHA-512: the secret is "1234567890" repeated to the hash's length);
        // the SHA-384 line and the third time are the same construction, worked out with another implementation
        for (algo, len, codes) in [
            (Algo::Sha1, 20, ["94287082", "07081804", "65353130"]),
            (Algo::Sha256, 32, ["46119246", "68084774", "77737706"]),
            (Algo::Sha384, 48, ["12260385", "93607533", "33578931"]),
            (Algo::Sha512, 64, ["90693936", "25091201", "47863826"]),
        ] {
            let t = Totp {
                secret: b"1234567890".iter().copied().cycle().take(len).collect(),
                digits: 8,
                period: 30,
                algo,
                issuer: String::new(),
                account: String::new(),
            };
            for (time, code) in [59, 1111111109, 20000000000].into_iter().zip(codes) {
                assert_eq!(t.code_at(time), code, "{len} byte secret at {time}");
            }
        }
    }

    /// An address pasted from anywhere is untrusted input.
    mod hostile_input {
        use super::*;
        use proptest::prelude::*;

        #[test]
        fn percent_followed_by_a_multibyte_character() {
            // `%` then a multibyte character used to slice a &str in the middle of it (3 bytes: ਸ, €)
            assert!(Totp::parse("otpauth://totp/x?secret=GEZDGNBV&issuer=%ਸ1").is_some());
            assert!(Totp::parse("otpauth://totp/x?secret=GEZDGNBV&issuer=%€").is_some());
            assert!(Totp::parse("otpauth://totp/%ਸ").is_none());
            // and an escape must be two hex digits: "+1" is not one (the `+` is a space, as in any query string)
            assert_eq!(
                Totp::parse("otpauth://totp/x?secret=GEZDGNBV&issuer=%+1")
                    .unwrap()
                    .issuer,
                "% 1"
            );
        }

        #[test]
        fn percent_escapes_decode_at_the_very_end_too() {
            let t = Totp::parse("otpauth://totp/a%3Ab?secret=GEZDGNBV&issuer=x%41").unwrap();
            assert_eq!(t.issuer, "xA");
            assert_eq!(
                (t.issuer.as_str(), t.account.as_str()),
                ("xA", "b"),
                "label split on the decoded colon"
            );
        }

        proptest! {
            #[test]
            fn parse_never_panics(s in any::<String>()) {
                let _ = Totp::parse(&s);
            }

            #[test]
            fn otpauth_addresses_never_panic(label in any::<String>(), query in any::<String>()) {
                let _ = Totp::parse(&format!("otpauth://totp/{label}?{query}"));
            }

            #[test]
            fn codes_are_always_the_right_width(
                secret in prop::collection::vec(any::<u8>(), 1..64),
                digits in 1u32..=8,
                period in 1u64..=600,
                algo in 0u8..4,
                time in any::<u64>(),
            ) {
                let t = Totp {
                    secret,
                    digits,
                    period,
                    algo: [Algo::Sha1, Algo::Sha256, Algo::Sha384, Algo::Sha512][algo as usize],
                    issuer: String::new(),
                    account: String::new(),
                };
                let code = t.code_at(time);
                prop_assert_eq!(code.len(), digits as usize);
                prop_assert!(code.bytes().all(|b| b.is_ascii_digit()));
                prop_assert_eq!(group(&code).replace(' ', ""), code);
            }
        }
    }
}
