//! The site rule, case by case, and the bytes a site receives, field by field. `tests/vectors/passkey.json` holds what one
//! fixed key makes, as accepted by a server library that is not ours; `tests/extension/live.mjs` tries a real site.

use super::authenticator::Ceremony;
use super::{decode, encode, rp};
use crate::browser::address::Address;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

fn allowed(rp_id: &str, page: &str) -> bool {
    rp::allowed(
        rp_id,
        &Address::page(page).unwrap_or_else(|| panic!("{page} is an origin")),
    )
}

#[test]
fn a_page_may_name_its_own_site_and_the_domain_above_it() {
    for (rp_id, page) in [
        ("example.com", "https://example.com"),
        ("example.com", "https://login.example.com"),
        ("example.com", "https://a.b.example.com:8443"),
        ("b.example.com", "https://a.b.example.com"),
        ("example.co.uk", "https://www.example.co.uk"),
        ("someone.github.io", "https://someone.github.io"),
        ("localhost", "http://localhost:3000"),
        ("localhost", "https://localhost"),
        // a name of a home network, on which nothing is registered: itself, but not what is above it
        ("nas.local", "https://nas.local"),
    ] {
        assert!(allowed(rp_id, page), "{rp_id} on {page}");
    }
}

#[test]
fn a_page_may_name_no_other_site() {
    for (rp_id, page) in [
        ("login.example.com", "https://example.com"),
        ("other.example.com", "https://login.example.com"),
        ("example.org", "https://example.com"),
        ("ample.com", "https://example.com"),
        ("example.com", "https://example.com.evil.org"),
        ("com", "https://example.com"),
        ("co.uk", "https://example.co.uk"),
        ("github.io", "https://someone.github.io"),
        ("local", "https://nas.local"),
        ("example.com", "http://example.com"),
        ("example.com", "http://login.example.com"),
        ("192.168.1.1", "https://192.168.1.1"),
        ("168.1.1", "https://192.168.1.1"),
        ("1", "https://192.168.1.1"),
        ("[::1]", "https://[::1]"),
        ("Example.com", "https://example.com"),
        (".example.com", "https://login.example.com"),
        ("example.com.", "https://example.com"),
        ("", "https://example.com"),
        (".", "https://example.com"),
        ("localhost", "http://app.localhost:3000"),
        ("https://example.com", "https://example.com"),
    ] {
        assert!(!allowed(rp_id, page), "{rp_id:?} on {page}");
    }
}

const ORIGIN: &str = "https://login.example.com";

fn ceremony(verified: bool) -> Ceremony<'static> {
    Ceremony {
        rp_id: "example.com",
        origin: ORIGIN,
        challenge: b"\xff\xfe challenge",
        verified,
    }
}

#[test]
fn a_new_passkey_is_described_byte_by_byte() {
    for (verified, flags) in [(false, 0x59), (true, 0x5d)] {
        let c = ceremony(verified).create();
        assert_eq!(
            String::from_utf8(c.client_data).unwrap(),
            r#"{"type":"webauthn.create","challenge":"__4gY2hhbGxlbmdl","origin":"https://login.example.com","crossOrigin":false}"#
        );
        let data = &c.authenticator_data;
        assert_eq!(data.len(), 164);
        assert_eq!(data[..32], Sha256::digest(b"example.com")[..]);
        assert_eq!(data[32], flags);
        assert_eq!(data[33..53], [0; 20], "no counter, no model");
        assert_eq!(data[53..55], [0, 32]);
        assert_eq!(data[55..87], c.id);
        let key = SigningKey::from_slice(&*c.private_key).unwrap();
        let point = key.verifying_key().to_sec1_point(false);
        assert_eq!(data[97..129], point.as_bytes()[1..33]);
        assert_eq!(data[132..164], point.as_bytes()[33..]);
        assert_eq!(c.public_key[26..], *point.as_bytes());
        assert_eq!(c.public_key.len(), 91);
        assert_eq!(
            c.attestation[..29],
            *b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData\x58"
        );
        assert_eq!(c.attestation[29] as usize, data.len());
        assert_eq!(c.attestation[30..], data[..]);
    }
    let (a, b) = (ceremony(false).create(), ceremony(false).create());
    assert!(a.id != b.id && a.private_key != b.private_key);
}

#[test]
fn a_signature_covers_the_site_the_page_and_the_flags() {
    let new = ceremony(false).create();
    let point = VerifyingKey::from_sec1_bytes(&new.public_key[26..]).unwrap();
    for (verified, flags) in [(false, 0x19), (true, 0x1d)] {
        let s = ceremony(verified).sign(&*new.private_key).unwrap();
        assert!(
            String::from_utf8(s.client_data.clone())
                .unwrap()
                .starts_with(r#"{"type":"webauthn.get","#)
        );
        assert_eq!(s.authenticator_data.len(), 37);
        assert_eq!(s.authenticator_data[32], flags);
        let signature = Signature::from_der(&s.signature).unwrap();
        let message = [&s.authenticator_data[..], &Sha256::digest(&s.client_data)].concat();
        assert!(point.verify(&message, &signature).is_ok());
        for i in [0, 32, 36, 40] {
            let mut other = message.clone();
            other[i] ^= 1;
            assert!(point.verify(&other, &signature).is_err(), "byte {i}");
        }
    }
    assert!(ceremony(false).sign(&[0; 32]).is_none());
    assert!(ceremony(false).sign(b"short").is_none());
}

/// A change here is a change in what sites receive: check the new values with a WebAuthn server library before keeping them.
#[test]
fn the_bytes_are_those_a_server_library_accepted() {
    use zeroize::Zeroizing;
    let made = |verified| {
        let (secret, id) = (Zeroizing::new([7u8; 32]), [9u8; 32]);
        let c = ceremony(verified).describe(&SigningKey::from_slice(&*secret).unwrap(), secret, id);
        let s = ceremony(verified).sign(&*c.private_key).unwrap();
        serde_json::json!({
            "verified": verified,
            "rp_id": "example.com",
            "origin": ORIGIN,
            "challenge": encode(ceremony(verified).challenge),
            "id": encode(&c.id),
            "public_key": encode(&c.public_key),
            "create": { "client_data": encode(&c.client_data), "attestation": encode(&c.attestation) },
            "get": {
                "client_data": encode(&s.client_data),
                "authenticator_data": encode(&s.authenticator_data),
                "signature": encode(&s.signature),
            },
        })
    };
    let now = serde_json::json!([made(false), made(true)]);
    let kept: serde_json::Value = serde_json::from_str(include_str!("../../tests/vectors/passkey.json")).unwrap();
    assert_eq!(now, kept, "{now:#}");
}

#[test]
fn an_origin_cannot_break_out_of_the_client_data() {
    let odd = Ceremony {
        origin: r#"https://a","crossOrigin":true,"x":""#,
        ..ceremony(false)
    };
    let text = odd.create().client_data;
    let value: serde_json::Value = serde_json::from_slice(&text).unwrap();
    assert_eq!(value["origin"], odd.origin);
    assert_eq!(value["crossOrigin"], false);
}

mod hostile_input {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Whatever is allowed is the page's host, or its end after a dot.
        #[test]
        fn only_the_host_or_what_is_above_it(
            rp_id in "[a-z.:\\[\\]0-9]{0,16}", host in "[a-z0-9]{1,6}(\\.[a-z0-9]{1,6}){0,3}",
        ) {
            if let Some(page) = Address::page(&format!("https://{host}")) && rp::allowed(&rp_id, &page) {
                let above = format!(".{rp_id}");
                prop_assert!(rp_id == host || host.ends_with(&above));
            }
        }

        #[test]
        fn bytes_survive_being_written(bytes in prop::collection::vec(any::<u8>(), 0..80), text in ".{0,40}") {
            prop_assert_eq!(decode(&encode(&bytes)), Some(bytes));
            let _ = decode(&text);
        }
    }
}
