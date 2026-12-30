//! What is in the file, and that Scrigno reads it back as it was.

use super::*;
use crate::import;
use crate::passkey::encode;
use crate::vault::Field;
use std::io::Cursor;

fn read(data: &VaultData) -> Value {
    serde_json::from_str(&everything(data).text).unwrap()
}

/// Read the file back into the same vault: how many items it takes for new ones, and the vault after that.
fn back(data: &VaultData) -> (usize, usize, VaultData) {
    let found = import::read_from(Cursor::new(everything(data).text.as_bytes().to_vec())).unwrap();
    assert_eq!(found.left_out, import::LeftOut::default());
    let mut again = data.clone();
    let into = again.vaults[0].id.clone();
    let added = import::add(&mut again, found, &into, true);
    (added.items, added.already, again)
}

/// A vault with one item in it.
fn with(category: Category, fill: impl FnOnce(&mut Item)) -> VaultData {
    let mut data = VaultData::new("me");
    let mut item = Item::new(category, &data.vaults[0].id);
    item.title = "a".into();
    fill(&mut item);
    data.items.push(item);
    data
}

fn set(item: &mut Item, known: Known, value: &str) {
    item.fields.iter_mut().find(|f| known.matches(&f.label)).unwrap().value = value.into();
}

fn a_passkey(id: &[u8], replaced: bool) -> Passkey {
    let mut p = Passkey::default();
    p.id = encode(id);
    p.rp_id = "example.com".into();
    p.user_handle = encode(b"user");
    p.user_name = "me@example.com".into();
    p.private_key = encode(&[7; 32]);
    p.created = 1_709_211_900;
    p.replaced = replaced;
    p
}

#[test]
fn everything_but_the_trash_is_there_and_reads_back_the_same() {
    let mut data = crate::demo::sample();
    data.items[0].trashed_at = Some(now());
    data.items[1].archived = true;
    let live = data.items.len() - 1;
    let out = everything(&data);
    assert_eq!((out.items, out.passkeys, out.left_out), (live, 0, 0));
    let (new, already, _) = back(&data);
    assert_eq!((new, already), (0, live), "each is taken for the one it came from");
    let file = read(&data);
    assert!(!out.text.contains(&data.items[0].id));
    let archived = file["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["archivedDate"].is_string());
    assert_eq!(archived.count(), 1);
}

#[test]
fn attached_files_go_in_an_archive_that_reads_back_the_same() {
    let mut data = crate::demo::sample();
    let file = |name: &str, content: &[u8]| Attachment::new(name, content.to_vec());
    data.items[1].attachments = vec![file("scan.pdf", b"one"), file("Scan.pdf", b"two"), file("codes", b"3")];
    data.items[2].attachments = vec![file("scan.pdf", b"one")];
    data.items[0].attachments = vec![file("in the trash", b"4")];
    data.items[0].trashed_at = Some(now());
    let out = everything(&data);
    assert_eq!(out.files(), 4);
    let read = || import::read_from(Cursor::new(out.archive().unwrap().to_vec())).unwrap();
    let found = read();
    assert_eq!((found.left_out, found.files()), (import::LeftOut::default(), 4));
    let into = data.vaults[0].id.clone();
    let mut again = data.clone();
    let added = import::add(&mut again, found, &into, true);
    assert_eq!((added.items, added.files), (0, 0), "all of it is there already");
    let mut fresh = VaultData::new("other");
    let into = fresh.vaults[0].id.clone();
    let added = import::add(&mut fresh, read(), &into, true);
    assert_eq!((added.items, added.files, added.no_room), (data.items.len() - 1, 4, 0));
    let names = |i: &Item| i.attachments.iter().map(|a| a.name.clone()).collect::<BTreeSet<_>>();
    let there = fresh.items.iter().find(|i| i.title == data.items[1].title).unwrap();
    assert_eq!(
        names(there),
        ["Scan (2).pdf", "codes", "scan.pdf"].map(String::from).into()
    );
}

#[test]
fn a_card_and_a_person_fill_the_places_of_the_format() {
    let card = with(Category::CreditCard, |i| {
        set(i, known::NUMBER, "4242424242424242");
        set(i, known::EXPIRY, "04/2028");
        set(i, known::PIN, "1234");
    });
    let i = &read(&card)["items"][0];
    assert_eq!(i["type"], 3);
    assert_eq!(
        i["card"],
        json!({
            "cardholderName": null, "brand": null, "number": "4242424242424242", "expMonth": "4", "expYear": "2028", "code": null
        })
    );
    let pin = json!([{ "name": "PIN", "value": "1234", "type": 1, "linkedId": null }]);
    assert_eq!(i["fields"], pin);

    let odd = with(Category::CreditCard, |i| set(i, known::EXPIRY, "4/28"));
    let i = &read(&odd)["items"][0];
    assert_eq!(
        (&i["card"]["expMonth"], &i["fields"][0]["value"]),
        (&Value::Null, &json!("4/28"))
    );

    let person = with(Category::Identity, |i| {
        set(i, known::FIRST_NAME, "Anna");
        set(i, known::BIRTH_DATE, "1 May");
        set(i, known::ADDRESS, "Via Roma 1\n00100 Roma");
    });
    let i = &read(&person)["items"][0];
    assert_eq!(
        (&i["identity"]["firstName"], &i["identity"]["lastName"]),
        (&json!("Anna"), &Value::Null)
    );
    assert_eq!(i["identity"]["address1"], "Via Roma 1\n00100 Roma");
    assert_eq!(i["fields"][0]["value"], "1 May");
    let in_parts = with(Category::Identity, |i| {
        set(i, known::ADDRESS, "Via Roma 1");
        set(i, known::POSTAL_CODE, "00100");
        set(i, known::CITY, "Roma");
        set(i, known::PROVINCE, "RM");
        set(i, known::COUNTRY, "IT");
    });
    let i = &read(&in_parts)["items"][0]["identity"];
    assert_eq!(
        [&i["city"], &i["state"], &i["postalCode"], &i["country"]],
        ["Roma", "RM", "00100", "IT"]
    );
    let by_name = with(Category::Identity, |i| set(i, known::COUNTRY, "Italia"));
    let i = &read(&by_name)["items"][0];
    assert_eq!(
        (&i["identity"]["country"], &i["fields"][0]["value"]),
        (&Value::Null, &json!("Italia"))
    );
    for data in [card, odd, person, in_parts, by_name] {
        let (new, already, _) = back(&data);
        assert_eq!((new, already), (0, 1));
    }
}

/// The format has no place for these on such an item.
#[test]
fn what_has_no_place_of_its_own_becomes_a_field() {
    let data = with(Category::SecureNote, |i| {
        i.username = "me".into();
        i.password = "p".into();
        i.urls = vec!["https://a.it".into(), String::new()];
    });
    let i = &read(&data)["items"][0];
    let fields: Vec<_> = i["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (&f["value"], &f["type"]))
        .collect();
    assert_eq!(
        fields,
        [
            (&json!("me"), &json!(0)),
            (&json!("p"), &json!(1)),
            (&json!("https://a.it"), &json!(0))
        ]
    );
}

#[test]
fn a_vault_is_a_folder_and_the_tags_come_back() {
    let mut data = with(Category::Login, |i| i.tags = vec!["home".into(), "bank".into()]);
    let file = read(&data);
    assert_eq!(file["folders"][0]["name"], "home");
    assert_eq!(file["folders"][0]["id"], file["items"][0]["folderId"]);
    assert_eq!(file["items"][0]["fields"][0]["value"], "bank");
    assert!(
        file.get("collections").is_none(),
        "the sign of an organisation's export"
    );

    data.add_vault("Work");
    let file = read(&data);
    assert_eq!(file["folders"].as_array().unwrap().len(), 1);
    assert_eq!(file["folders"][0]["name"], data.vaults[0].name.as_str());
    assert_eq!(file["items"][0]["fields"][0]["value"], "home, bank");

    let found = import::read_from(Cursor::new(everything(&data).text.as_bytes().to_vec())).unwrap();
    let item = found.items().next().unwrap();
    let mut tags = item.tags.clone();
    tags.sort();
    assert_eq!(tags, ["Personal", "bank", "home"]);
    assert!(item.fields.is_empty());
}

#[test]
fn passkeys_go_with_their_keys_the_one_in_use_first() {
    let data = with(Category::Login, |i| {
        i.passkeys = vec![a_passkey(&[1; 32], true), a_passkey(&[2; 16], false)];
    });
    let file = read(&data);
    let keys = file["items"][0]["login"]["fido2Credentials"].as_array().unwrap();
    assert_eq!(keys[0]["credentialId"], "02020202-0202-0202-0202-020202020202");
    assert_eq!(keys[1]["credentialId"], format!("b64.{}", encode(&[1; 32])));
    assert_eq!(
        (&keys[0]["counter"], &keys[0]["discoverable"]),
        (&json!("0"), &json!("true"))
    );

    let mut found = import::read_from(Cursor::new(everything(&data).text.as_bytes().to_vec())).unwrap();
    let mut came = found.groups.remove(0).items.remove(0).passkeys.clone();
    // which one took the other's place is worked out again when they are added
    came[1].replaced = true;
    came.reverse();
    assert_eq!(came, data.items[0].passkeys);
}

#[test]
fn a_passkey_that_cannot_be_read_is_counted() {
    let data = with(Category::Login, |i| {
        i.passkeys = crate::demo::passkeys("example.com", "me")
    });
    let out = everything(&data);
    assert_eq!((out.items, out.passkeys, out.left_out), (1, 0, 2));
}

#[test]
fn an_ssh_key_comes_back_the_same() {
    let key = crate::ssh::keys::generate(crate::vault::KeyGenType::Ed25519, 0, "me@host").unwrap();
    let data = with(Category::SshKey, |i| i.ssh = Some(key));
    let i = &read(&data)["items"][0];
    assert_eq!(i["type"], 5);
    assert_eq!(
        i["sshKey"]["publicKey"],
        data.items[0].ssh.as_ref().unwrap().public_key.as_str()
    );
    let (new, already, _) = back(&data);
    assert_eq!((new, already), (0, 1));
}

#[test]
fn dates_are_ones_every_program_can_read() {
    let data = with(Category::Login, |i| {
        (i.created, i.updated) = (i64::MIN, i64::MAX);
        i.password_history = vec![(1_709_211_900, "old".into())];
    });
    let i = &read(&data)["items"][0];
    assert_eq!(i["creationDate"], "1970-01-01T00:00:00.000Z");
    assert!(crate::time::parse_iso(i["revisionDate"].as_str().unwrap()).unwrap() <= now());
    let old = json!([{ "lastUsedDate": "2024-02-29T13:05:00.000Z", "password": "old" }]);
    assert_eq!(i["passwordHistory"], old);
}

mod round_trip {
    use super::*;
    use proptest::prelude::*;

    fn an_item() -> impl Strategy<Value = Item> {
        let kind = prop::sample::select(vec![
            Category::Login,
            Category::SecureNote,
            Category::CreditCard,
            Category::Identity,
            Category::ApiCredential,
        ]);
        let more = prop::collection::vec((".{0,8}", ".{0,8}", any::<bool>()), 0..3);
        let texts = prop::collection::vec("\\PC{0,6}", 8);
        (kind, texts, more, "[a-z]{1,5}").prop_map(|(category, texts, more, title)| {
            let mut i = Item::new(category, "");
            i.title = title;
            i.notes.clone_from(&texts[0]);
            if category == Category::Login {
                i.username.clone_from(&texts[1]);
                i.password.clone_from(&texts[2]);
                i.urls = vec![texts[3].clone()];
            }
            for (f, value) in i.fields.iter_mut().zip(&texts[1..]) {
                // an address of blanks alone is no address
                f.value = value.trim().into();
            }
            i.fields.extend(more.into_iter().map(|(label, value, hidden)| Field {
                label,
                value,
                kind: if hidden { FieldKind::Concealed } else { FieldKind::Text },
            }));
            i
        })
    }

    proptest! {
        #[test]
        fn no_item_is_changed_on_the_way(items in prop::collection::vec(an_item(), 0..4)) {
            let mut data = VaultData::new("me");
            let vault = data.vaults[0].id.clone();
            let count = items.len();
            data.items = items;
            data.items.iter_mut().for_each(|i| i.vault.clone_from(&vault));
            let (new, already, _) = back(&data);
            prop_assert_eq!((new, already), (0, count));
        }
    }
}
