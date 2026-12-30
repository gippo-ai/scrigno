//! The readers and the merge, on made-up exports.

use super::*;
use crate::vault::{Category, FieldKind, VaultData, known};
use serde_json::{Value, json};
use std::io::{Cursor, Write};

mod files;
mod passkeys;

/// An archive with these entries.
fn zip_of(files: &[(&str, impl AsRef<[u8]>)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, text) in files {
        w.start_file(*path, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(text.as_ref()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn found(bytes: impl AsRef<[u8]>) -> Found {
    read_from(Cursor::new(bytes)).unwrap()
}

/// A 1PUX file with one vault holding `items`.
fn onepux(items: Value) -> Found {
    let data =
        json!({"accounts": [{"attrs": {}, "vaults": [{"attrs": {"name": "Family", "type": "U"}, "items": items}]}]});
    found(zip_of(&[
        ("export.attributes", r#"{"version": 3}"#),
        ("export.data", &data.to_string()),
        ("files/doc___a.pdf", "x"),
    ]))
}

fn bitwarden(items: Value) -> Found {
    found(json!({"encrypted": false, "folders": [{"id": "f1", "name": "Work"}], "items": items}).to_string())
}

fn field<'a>(item: &'a Item, label: &str) -> (&'a str, FieldKind) {
    let f = item.fields.iter().find(|f| f.label == label);
    let f = f.unwrap_or_else(|| panic!("no field {label:?} in {:?}", item.fields));
    (&f.value, f.kind)
}

#[test]
fn a_login_from_1password_comes_whole() {
    let f = onepux(json!([{
        "uuid": "u1", "favIndex": 1, "createdAt": 1614298956, "updatedAt": 1635346445, "state": "archived",
        "categoryUuid": "001",
        "details": {
            "loginFields": [
                {"value": "wendy", "name": "user", "fieldType": "T", "designation": "username"},
                {"value": "s3cret!", "name": "password", "fieldType": "P", "designation": "password"},
                {"value": "blue", "name": "colour", "fieldType": "T"},
                {"value": "✓", "name": "remember", "fieldType": "C"}],
            "notesPlain": "a note\nof two lines",
            "sections": [{"title": "Security", "fields": [
                {"title": "PIN", "id": "x", "value": {"concealed": "12345"}},
                {"title": "one-time password", "id": "y", "value": {"totp": "otpauth://totp/a?secret=JBSWY3DPEHPK3PXP"}},
                {"title": "second code", "id": "z", "value": {"totp": "JBSWY3DP"}},
                {"title": "new kind", "id": "k", "value": {"ssoLogin": {"provider": "Example"}}},
                {"title": "empty", "id": "e", "value": {"string": ""}}]}],
            "passwordHistory": [{"value": "older", "time": 1458322355}]},
        "overview": {"title": "Dropbox", "url": "https://www.dropbox.com/", "tags": ["cloud"],
            "urls": [{"url": "https://www.dropbox.com/"}, {"url": "https://dropbox.com"}]}
    }]));
    assert_eq!((f.source, f.left_out), (Source::OnePassword, LeftOut::default()));
    assert_eq!(f.groups[0].name, "Family");
    let i = &f.groups[0].items[0];
    assert_eq!((i.category, i.title.as_str()), (Category::Login, "Dropbox"));
    assert_eq!((i.username.as_str(), i.password.as_str()), ("wendy", "s3cret!"));
    assert_eq!(i.urls, ["https://www.dropbox.com/", "https://dropbox.com"]);
    assert_eq!((i.favorite, i.archived), (true, true));
    assert_eq!((i.created, i.updated), (1614298956, 1635346445));
    assert_eq!(i.tags, ["cloud"]);
    assert_eq!(i.notes, "a note\nof two lines");
    assert_eq!(i.otp, "otpauth://totp/a?secret=JBSWY3DPEHPK3PXP");
    assert_eq!(i.password_history, [(1458322355, "older".to_string())]);
    assert_eq!(field(i, "PIN"), ("12345", FieldKind::Concealed));
    assert_eq!(field(i, "second code"), ("JBSWY3DP", FieldKind::Concealed));
    assert_eq!(field(i, "colour"), ("blue", FieldKind::Text));
    assert_eq!(field(i, "new kind").0, "Example", "a kind we do not know is still kept");
    assert_eq!(i.fields.len(), 4);
    assert!(!i.cli_access, "nothing is opened to scripts by an import");
}

#[test]
fn other_kinds_from_1password_find_their_place() {
    let one = |category: &str, fields: Value| {
        let f = onepux(json!([{"categoryUuid": category, "overview": {"title": "t"},
            "details": {"sections": [{"title": "", "fields": fields}]}}]));
        let left = f.left_out;
        (f.groups.into_iter().next().unwrap().items.remove(0), left)
    };
    let (card, _) = one(
        "002",
        json!([
        {"title": "titolare", "id": "cardholder", "value": {"string": "W A"}},
        {"title": "numero", "id": "ccnum", "value": {"creditCardNumber": "4111111111111111"}},
        {"title": "scadenza", "id": "expiry", "value": {"monthYear": 202801}},
        {"title": "tipo", "id": "type", "value": {"creditCardType": "visa"}}]),
    );
    assert_eq!(card.category, Category::CreditCard);
    let value = |i: &Item, k: crate::vault::Known| i.field(k).unwrap_or_default().to_string();
    assert_eq!(value(&card, known::CARDHOLDER), "W A");
    assert_eq!(value(&card, known::NUMBER), "4111111111111111");
    assert_eq!(value(&card, known::EXPIRY), "01/2028");
    assert_eq!(field(&card, "tipo").0, "visa");

    let (person, _) = one(
        "004",
        json!([
        {"title": "nome", "id": "firstname", "value": {"string": "Wendy"}},
        {"title": "nascita", "id": "birthdate", "value": {"date": 1709211900}},
        {"title": "email", "id": "email", "value": {"email": {"email_address": "w@example.com", "provider": null}}},
        {"title": "casa", "id": "address", "value": {"address":
            {"street": "Via Roma 1", "city": "Milano", "zip": "20100", "state": "MI", "country": "it"}}}]),
    );
    assert_eq!(value(&person, known::FIRST_NAME), "Wendy");
    assert_eq!(value(&person, known::BIRTH_DATE), "2024-02-29");
    assert_eq!(value(&person, known::EMAIL), "w@example.com");
    let parts = [
        known::ADDRESS,
        known::POSTAL_CODE,
        known::CITY,
        known::PROVINCE,
        known::COUNTRY,
    ];
    assert_eq!(
        parts.map(|k| value(&person, k)),
        ["Via Roma 1", "20100", "Milano", "MI", "it"]
    );

    let (server, _) = one(
        "110",
        json!([
        {"title": "URL", "id": "url", "value": {"string": "https://srv.example.com"}},
        {"title": "username", "id": "username", "value": {"string": "root"}},
        {"title": "password", "id": "password", "value": {"concealed": "pw"}},
        {"title": "console password", "id": "admin_console_password", "value": {"concealed": "pw2"}}]),
    );
    assert_eq!(
        (server.category, server.username.as_str(), server.password.as_str()),
        (Category::Login, "root", "pw")
    );
    assert_eq!(server.urls, ["https://srv.example.com"]);
    assert_eq!(field(&server, "console password"), ("pw2", FieldKind::Concealed));

    let (bank, _) = one(
        "101",
        json!([{"title": "IBAN", "id": "iban", "value": {"string": "IT60"}}]),
    );
    assert_eq!((bank.category, field(&bank, "IBAN").0), (Category::SecureNote, "IT60"));

    let (doc, left) = one(
        "006",
        json!([{"title": "scan", "id": "s", "value": {"file": {"fileName": "a.pdf"}}}]),
    );
    assert_eq!((doc.category, left.files), (Category::SecureNote, 1));
}

#[test]
fn an_item_that_points_at_another_says_its_name() {
    let f = onepux(json!([
        {"uuid": "a", "categoryUuid": "001", "overview": {"title": "Bank"}, "details": {}},
        {"uuid": "b", "categoryUuid": "003", "overview": {"title": ""}, "details": {"sections": [{"fields": [
            {"title": "see", "id": "r", "value": {"reference": "a"}}]}]}}]));
    let note = &f.groups[0].items[1];
    assert_eq!(field(note, "see").0, "Bank");
    assert_eq!(note.title, "Imported item");
}

/// An Ed25519 key made for the test, in PKCS#8 as 1Password writes it: 48 bytes, the last 32 being the seed (RFC 8410).
fn pkcs8_key() -> String {
    use base64::Engine;
    let mut der = data_encoding::HEXLOWER
        .decode(b"302e020100300506032b657004220420")
        .unwrap();
    der.extend([7; 32]);
    let body = base64::engine::general_purpose::STANDARD.encode(der);
    format!("-----BEGIN {0}-----\n{body}\n-----END {0}-----\n", "PRIVATE KEY")
}

#[test]
fn an_ssh_key_is_usable_or_kept_as_a_note() {
    let key = |private: &str| {
        onepux(
            json!([{"categoryUuid": "114", "overview": {"title": "laptop"}, "details": {"sections": [{"fields": [
            {"title": "private key", "id": "private_key", "value": {"sshKey": {"privateKey": private, "metadata": {}}}}]}]}}]),
        )
    };
    let f = key(&pkcs8_key());
    let item = &f.groups[0].items[0];
    assert_eq!((item.category, f.left_out.keys), (Category::SshKey, 0));
    assert_eq!(item.ssh.as_ref().unwrap().key_type, "Ed25519");
    let f = key("-----BEGIN SOMETHING ELSE-----");
    let item = &f.groups[0].items[0];
    assert_eq!((item.category, f.left_out.keys), (Category::SecureNote, 1));
    assert_eq!(
        field(item, "Private key"),
        ("-----BEGIN SOMETHING ELSE-----", FieldKind::Concealed)
    );
}

#[test]
fn a_login_from_bitwarden_comes_whole() {
    let f = bitwarden(json!([{
        "type": 1, "name": "Mail", "notes": "n", "favorite": true, "folderId": "f1",
        "creationDate": "2024-02-29T13:05:00.000Z", "revisionDate": "2024-02-29T13:05:00.000Z", "deletedDate": null,
        "fields": [{"name": "pin", "value": "99", "type": 1}, {"name": "vip", "value": "true", "type": 2},
            {"name": "link", "value": null, "type": 3, "linkedId": 100}],
        "passwordHistory": [{"lastUsedDate": "2024-02-29T13:05:00.000Z", "password": "older"}],
        "login": {"uris": [{"match": null, "uri": "https://mail.example.com"}], "username": "me", "password": "pw",
            "totp": "steam://ABCDEF", "fido2Credentials": [{"credentialId": "x"}]}
    }]));
    assert_eq!(f.source, Source::Bitwarden);
    assert_eq!(
        f.left_out,
        LeftOut {
            passkeys: 1,
            ..Default::default()
        }
    );
    let i = &f.groups[0].items[0];
    assert_eq!(
        (i.title.as_str(), i.username.as_str(), i.password.as_str()),
        ("Mail", "me", "pw")
    );
    assert_eq!(
        (i.urls.as_slice(), i.tags.as_slice()),
        (&["https://mail.example.com".to_string()][..], &["Work".to_string()][..])
    );
    assert_eq!((i.created, i.favorite, i.trashed_at), (1_709_211_900, true, None));
    assert_eq!(i.password_history, [(1_709_211_900, "older".to_string())]);
    assert_eq!(field(i, "pin"), ("99", FieldKind::Concealed));
    assert_eq!(i.otp, "", "not a code Scrigno can make");
    assert_eq!(field(i, "One-time code"), ("steam://ABCDEF", FieldKind::Concealed));
}

#[test]
fn other_kinds_from_bitwarden_find_their_place() {
    let f = bitwarden(json!([
        {"type": 3, "name": "Visa", "card": {"cardholderName": "W A", "brand": "Visa", "number": "4111", "expMonth": "1", "expYear": "28", "code": "123"}},
        {"type": 4, "name": "Me", "identity": {"title": "Ms", "firstName": "Wendy", "address1": "Via Roma 1", "city": "Milano", "country": "IT", "ssn": "123"}},
        {"type": 5, "name": "key", "sshKey": {"privateKey": pkcs8_key(), "publicKey": "", "keyFingerprint": ""}},
        {"type": 6, "name": "Bank", "bankAccount": {"bankName": "B", "accountNumber": "42"}},
        {"type": 2, "name": "Gone", "notes": "x", "deletedDate": "2024-02-29T13:05:00.000Z"}]));
    let [card, person, key, bank, gone] = &f.groups[0].items[..] else {
        panic!()
    };
    assert_eq!(card.field(known::EXPIRY).unwrap(), "01/2028");
    assert_eq!(card.field(known::SECURITY_CODE).unwrap(), "123");
    assert_eq!(field(card, "Brand").0, "Visa");
    assert!(
        !card.fields.iter().any(|f| f.label.starts_with("Exp ")),
        "the expiry is there once"
    );
    let parts = [known::ADDRESS, known::POSTAL_CODE, known::CITY, known::COUNTRY];
    assert_eq!(
        parts.map(|k| person.field(k).unwrap_or_default()),
        ["Via Roma 1", "", "Milano", "IT"]
    );
    assert_eq!(field(person, "Ssn"), ("123", FieldKind::Concealed));
    assert_eq!(key.category, Category::SshKey);
    assert_eq!(
        (bank.category, field(bank, "Account number")),
        (Category::SecureNote, ("42", FieldKind::Concealed))
    );
    let since = crate::time::now() - gone.trashed_at.unwrap();
    assert!((0..60).contains(&since), "the trash keeps it for its 30 days from now");
}

#[test]
fn dates_to_come_count_as_now_and_old_passwords_go_newest_first() {
    let f = onepux(
        json!([{"createdAt": 5, "updatedAt": i64::MAX, "overview": {"title": "x"}, "details": {
        "passwordHistory": [{"value": "first", "time": 1}, {"value": "", "time": 9}, {"value": "second", "time": 2}]}}]),
    );
    let i = &f.groups[0].items[0];
    assert_eq!(i.created, 5);
    assert!(i.updated <= crate::time::now());
    assert_eq!(
        i.password_history,
        [(2, "second".to_string()), (1, "first".to_string())]
    );
}

#[test]
fn the_kind_of_file_is_told_from_its_contents() {
    let bw = json!({"items": [{"type": 2, "name": "n"}]}).to_string();
    assert_eq!(found(zip_of(&[("data.json", &bw)])).source, Source::Bitwarden);
    assert_eq!(found(format!("\u{feff}{bw}")).source, Source::Bitwarden);
    assert_eq!(found("title,username,password\na,b,c\n").source, Source::Csv);
    let error = |bytes: &[u8]| read_from(Cursor::new(bytes)).err().unwrap();
    for bad in [
        &b""[..],
        b"hello",
        b"{}",
        b"{\"items\": 3}",
        b"\xff\xfe",
        b"PK\x03\x04",
        &zip_of(&[("a", "b")]),
    ] {
        assert_eq!(error(bad), unreadable(), "{bad:?}");
    }
    assert!(error(br#"{"encrypted": true, "data": "2.x"}"#).contains("encrypted"));
    assert!(read(Path::new("/")).is_err());
}

#[test]
fn a_file_that_unpacks_to_too_much_is_refused() {
    let big = " ".repeat(MAX as usize + 1);
    let bomb = zip_of(&[("export.data", &big)]);
    assert!(bomb.len() < 1024 * 1024);
    assert_eq!(read_from(Cursor::new(bomb)).err().unwrap(), too_big());
}

#[test]
fn importing_again_adds_nothing_and_vaults_are_kept_or_not() {
    let read = || {
        onepux(json!([
        {"categoryUuid": "001", "overview": {"title": "a"}, "details": {"password": "1"}},
        {"categoryUuid": "002", "overview": {"title": "c"}, "details": {}}]))
    };
    let mut data = VaultData::new("me");
    let first = data.vaults[0].id.clone();
    assert_eq!(
        add(&mut data, read(), &first, true),
        Added {
            items: 2,
            already: 0,
            vaults: 1,
            passkeys: 0,
            ..Default::default()
        }
    );
    assert_eq!(data.vaults[1].name, "Family");
    assert!(data.items.iter().all(|i| i.vault == data.vaults[1].id));
    // moved and tagged since: still the same items
    data.items[0].vault.clone_from(&first);
    data.items[0].tags.push("seen".into());
    assert_eq!(
        add(&mut data, read(), &first, true),
        Added {
            items: 0,
            already: 2,
            vaults: 0,
            passkeys: 0,
            ..Default::default()
        }
    );
    data.items[0].password = "2".into();
    assert_eq!(
        add(&mut data, read(), &first, false),
        Added {
            items: 1,
            already: 1,
            vaults: 0,
            passkeys: 0,
            ..Default::default()
        }
    );
    assert_eq!(data.items[2].vault, first);
    assert_eq!((data.items.len(), data.vaults.len()), (3, 2));
    // one in the trash does not stand in the way of a new one
    data.items.iter_mut().for_each(|i| i.trashed_at = Some(1));
    assert_eq!(
        add(&mut data, read(), &first, true),
        Added {
            items: 2,
            already: 0,
            vaults: 0,
            passkeys: 0,
            ..Default::default()
        }
    );
}

mod hostile_input {
    use super::*;
    use proptest::prelude::*;

    /// JSON of any shape, with the names the readers look for so that they get somewhere.
    fn any_json() -> impl Strategy<Value = Value> {
        const KEYS: &str = "accounts|vaults|attrs|items|overview|details|sections|fields|loginFields|value|id|title|name|type|\
            categoryUuid|urls|url|uuid|totp|sshKey|privateKey|monthYear|date|address|email|reference|passwordHistory|time|\
            login|uris|uri|card|expMonth|expYear|identity|collectionIds|folderId|folders|creationDate|deletedDate|encrypted|fido2Credentials|rpId|credentialId|counter";
        let leaf = prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(Value::from),
            any::<i64>().prop_map(Value::from),
            "(001|002|004|112|114|ccnum|username|1|x|é|2024-02-29T13:05:00Z)".prop_map(Value::from),
            any::<String>().prop_map(Value::from),
        ];
        leaf.prop_recursive(8, 96, 6, |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
                prop::collection::vec((KEYS, inner), 0..6).prop_map(|kv| Value::Object(kv.into_iter().collect())),
            ]
        })
    }

    proptest! {
        #[test]
        fn any_bytes_are_read_or_refused(bytes in any::<Vec<u8>>()) {
            let _ = read_from(Cursor::new(bytes));
        }

        #[test]
        fn every_item_is_added_or_said_to_be_there(items in prop::collection::vec(any_json(), 0..4), onepassword in any::<bool>()) {
            let count = items.len();
            let f = if onepassword { onepux(Value::from(items)) } else { bitwarden(Value::from(items)) };
            prop_assert_eq!(f.items().count(), count);
            prop_assert!(f.items().all(|i| !i.title.is_empty()));
            let mut data = VaultData::new("me");
            let into = data.vaults[0].id.clone();
            let added = add(&mut data, f, &into, true);
            prop_assert_eq!(added.items, count);
            prop_assert_eq!(data.items.len(), count);
        }
    }
}

#[test]
fn an_identity_imported_with_its_address_in_one_line_is_still_the_same() {
    let person = json!({"type": 4, "name": "Me", "identity": {"firstName": "Wendy", "address1": "Via Roma 1", "address2": "int. 2",
        "postalCode": "20100", "city": "Milano", "state": "MI", "country": "IT"}});
    let onepux_person = json!([{"categoryUuid": "004", "overview": {"title": "Me"}, "details": {"sections": [{"title": "", "fields": [
        {"title": "nome", "id": "firstname", "value": {"string": "Wendy"}},
        {"title": "casa", "id": "address", "value": {"address":
            {"street": "Via Roma 1, int. 2", "city": "Milano", "zip": "20100", "state": "MI", "country": "IT"}}}]}]}}]);
    for (found, line) in [
        (bitwarden(json!([person])), "Via Roma 1, int. 2, 20100, Milano, MI, IT"),
        (onepux(onepux_person), "Via Roma 1, int. 2, 20100 Milano, MI, IT"),
    ] {
        let mut data = crate::vault::VaultData::new("me");
        let into = data.vaults[0].id.clone();
        // as an earlier version made it
        let mut old = Item::new(Category::Identity, &into);
        old.title = "Me".into();
        for (k, v) in [(known::FIRST_NAME, "Wendy"), (known::ADDRESS, line)] {
            old.fields.iter_mut().find(|f| k.matches(&f.label)).unwrap().value = v.into();
        }
        data.items.push(old);
        let added = add(&mut data, found, &into, true);
        assert_eq!((added.items, added.already), (0, 1), "{line}");
    }
}
