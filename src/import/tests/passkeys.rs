//! Passkeys from Bitwarden's export: which come in, that they still sign, and where they go.

use super::*;
use crate::passkey::{MAX_ID, authenticator::Ceremony, bytes, decode, encode};
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};

/// Made for these tests with WebCrypto, which is what Bitwarden makes its keys with: PKCS#8, and the public point.
const KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg2MkAM64w7M-2dy-05zEIpXeNdm-9dcbVISHJNb0E0FqhRANCAARRWQR44IR5Kvi1MD7PXiKwGGUAtjvdOQwdgNKll0JfYp2fQ5_Q6-nIeCkJEfSLp360s2w12c5G7f2th1y-Oe6c";
const PUBLIC: &str = "BFFZBHjghHkq-LUwPs9eIrAYZQC2O905DB2A0qWXQl9inZ9Dn9Dr6ch4KQkR9IunfrSzbDXZzkbt_a2HXL457pw";
/// The same on P-384.
const P384: &str = "MIG2AgEAMBAGByqGSM49AgEGBSuBBAAiBIGeMIGbAgEBBDAhaFzX1rUpCNAt7pT3_MIBloPFf1KY51YNj_WAHQwoXEo8FTpSzJjEvnx8zT5KhXShZANiAAQVU6c3UIaSaa7P-MsdvjZxiW2bRHuSoRLhUMFbHOXD7KC5a1ca6GCUn_FrF8590F7CoUu15d3lLFVbVEm3eUlF-S4SMQ_ncozjknzQMnokWVD2lKy93KuPloQhWL0qVL0";
const ID: &str = "d548826e-79b4-db40-a3d8-11116f7e8349";

fn passkey(changes: Value) -> Value {
    let mut p = json!({
        "credentialId": ID, "keyType": "public-key", "keyAlgorithm": "ECDSA", "keyCurve": "P-256", "keyValue": KEY,
        "rpId": "example.com", "userHandle": "dXNlcg", "userName": "me@example.com", "counter": "0", "rpName": "Example",
        "userDisplayName": "Me", "discoverable": "true", "creationDate": "2024-02-29T13:05:00.000Z"
    });
    for (key, value) in changes.as_object().unwrap() {
        p[key] = value.clone();
    }
    p
}

fn login(name: &str, passkeys: Value) -> Value {
    json!({"type": 1, "name": name, "login": {"username": "me", "fido2Credentials": passkeys}})
}

/// The passkeys of a login with this one, and how many were left out.
fn read(changes: Value) -> (Vec<crate::vault::Passkey>, usize) {
    let f = bitwarden(json!([login("a", json!([passkey(changes)]))]));
    (f.groups[0].items[0].passkeys.clone(), f.left_out.passkeys)
}

fn into(data: &mut VaultData, items: Value) -> Added {
    let first = data.vaults[0].id.clone();
    add(data, bitwarden(items), &first, true)
}

#[test]
fn one_from_bitwarden_comes_whole_and_signs() {
    let (list, left_out) = read(json!({}));
    let [p] = &list[..] else { panic!("one passkey") };
    assert_eq!(left_out, 0);
    // the sixteen bytes the UUID stands for, in the order it is written
    let id = decode(&p.id).unwrap();
    assert_eq!(id, 0xd548826e_79b4_db40_a3d8_11116f7e8349_u128.to_be_bytes());
    assert_eq!(
        bytes(&p.id, MAX_ID).as_ref(),
        Some(&p.id),
        "written as a request writes it"
    );
    assert_eq!(
        (p.rp_id.as_str(), p.user_handle.as_str()),
        ("example.com", encode(b"user").as_str())
    );
    assert_eq!(
        (p.user_name.as_str(), p.display_name.as_str()),
        ("me@example.com", "Me")
    );
    assert_eq!((p.created, p.replaced), (1_709_211_900, false));

    let ceremony = Ceremony {
        rp_id: &p.rp_id,
        origin: "https://example.com",
        challenge: &[7; 32],
        verified: false,
    };
    let signed = ceremony.sign(&decode(&p.private_key).unwrap()).unwrap();
    let text = [
        &signed.authenticator_data[..],
        &<sha2::Sha256 as sha2::Digest>::digest(&signed.client_data),
    ]
    .concat();
    let public = VerifyingKey::from_sec1_bytes(&decode(PUBLIC).unwrap()).unwrap();
    let signature = Signature::from_der(&signed.signature).unwrap();
    public.verify(&text, &signature).unwrap();
}

#[test]
fn an_identifier_from_elsewhere_is_kept_as_it_was() {
    let (list, _) = read(json!({"credentialId": "b64.AQIDBA"}));
    assert_eq!(list[0].id, "AQIDBA");
}

#[test]
fn what_could_not_sign_in_is_left_out_and_counted() {
    for changes in [
        json!({"keyValue": P384, "keyCurve": "P-384"}),
        json!({"keyValue": "AAAA"}),
        json!({"keyValue": ""}),
        json!({"counter": "12"}),
        json!({"counter": null}),
        json!({"credentialId": "b64."}),
        json!({"credentialId": "x"}),
        json!({"credentialId": "é".repeat(18)}),
        json!({"userHandle": null}),
        json!({"userHandle": encode(&[1; 65])}),
        json!({"rpId": ""}),
        json!({"rpId": "example.com/a"}),
        json!({"rpId": "example.com:8443"}),
        json!({"rpId": "192.0.2.1"}),
    ] {
        assert_eq!(read(changes.clone()), (vec![], 1), "{changes}");
    }
    // a note with one, which no request would look into
    let mut note = login("a", json!([passkey(json!({}))]));
    note["type"] = json!(2);
    let f = bitwarden(json!([note]));
    assert_eq!((f.passkeys(), f.left_out.passkeys), (0, 1));
}

#[test]
fn a_login_that_came_without_its_passkey_gets_it_once() {
    let mut data = VaultData::new("me");
    into(&mut data, json!([login("a", json!([])), login("b", json!([]))]));
    let again = || json!([login("a", json!([passkey(json!({}))])), login("b", json!([]))]);
    let added = into(&mut data, again());
    assert_eq!((added.items, added.already, added.passkeys), (0, 2, 1));
    assert_eq!((data.items.len(), data.items[0].passkeys.len()), (2, 1));
    let added = into(&mut data, again());
    assert_eq!((added.items, added.already, added.passkeys), (0, 2, 0));
    assert_eq!(data.items[0].passkeys.len(), 1);

    // the login has changed since, so it comes again; its passkey is there
    data.items[0].password = "new".into();
    let added = into(&mut data, again());
    assert_eq!((added.items, added.already, added.passkeys), (1, 1, 0));
    assert!(data.items[2].passkeys.is_empty());

    // what is in the trash does not count as there
    data.items.iter_mut().for_each(|i| i.trashed_at = Some(1));
    let added = into(&mut data, again());
    assert_eq!((added.items, added.already, added.passkeys), (2, 0, 1));
}

#[test]
fn the_newest_of_an_account_is_the_one_in_use() {
    let made = |id: &str, year: u32, user: &str| {
        let id = format!("b64.{}", encode(id.as_bytes()));
        passkey(json!({"credentialId": id, "creationDate": format!("{year}-01-01T00:00:00Z"), "userHandle": user}))
    };
    let mut data = VaultData::new("me");
    into(&mut data, json!([login("a", json!([made("one", 2023, "AAAA")]))]));
    let more = json!([
        login("b", json!([made("two", 2022, "AAAA")])),
        login("c", json!([made("three", 2021, "BBBB")]))
    ]);
    into(&mut data, more);
    let replaced = |data: &VaultData| -> Vec<bool> { data.items.iter().map(|i| i.passkeys[0].replaced).collect() };
    assert_eq!(replaced(&data), [false, true, false]);
    into(&mut data, json!([login("d", json!([made("four", 2024, "AAAA")]))]));
    assert_eq!(replaced(&data), [true, true, false, false]);
}

mod hostile_input {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn each_is_kept_or_counted(
            many in prop::collection::vec(("(b64\\.)?[A-Za-z0-9_-]{0,40}|\\PC{0,40}", "\\PC{0,20}|[A-Za-z0-9_-]{0,90}", 0..3u8), 0..6),
        ) {
            let list: Vec<Value> = many
                .iter()
                .map(|(id, handle, counter)| {
                    passkey(json!({"credentialId": id, "userHandle": handle, "counter": counter.to_string()}))
                })
                .collect();
            let f = bitwarden(json!([login("a", Value::from(list))]));
            prop_assert_eq!(f.passkeys() + f.left_out.passkeys, many.len());
            let ids: std::collections::HashSet<String> = f.items().flat_map(|i| &i.passkeys).map(|p| p.id.clone()).collect();
            let mut data = VaultData::new("me");
            let first = data.vaults[0].id.clone();
            let added = add(&mut data, f, &first, true);
            prop_assert_eq!(added.passkeys, ids.len());
            prop_assert!(data.items[0].passkeys.iter().all(|p| ids.contains(&p.id)));
        }

        #[test]
        fn any_key_is_read_or_refused(key in prop::collection::vec(any::<u8>(), 0..200), at in 0..138usize, to in any::<u8>()) {
            let _ = read(json!({"keyValue": encode(&key)}));
            // nearly a key: what is taken can sign
            let mut near = decode(KEY).unwrap();
            near[at] = to;
            let (list, left_out) = read(json!({"keyValue": encode(&near)}));
            prop_assert_eq!(list.len() + left_out, 1);
            for p in list {
                prop_assert!(p256::SecretKey::from_slice(&decode(&p.private_key).unwrap()).is_ok());
            }
        }
    }
}
