//! The files an export has beside its items: each goes to its own item, and what cannot is counted.

use super::*;
use crate::vault::{Attachment, MAX_FILE, MAX_TOTAL};

fn onepux_with(items: &Value, files: &[(&str, &[u8])]) -> Found {
    let data =
        json!({"accounts": [{"attrs": {}, "vaults": [{"attrs": {"name": "Family"}, "items": items}]}]}).to_string();
    let mut all: Vec<(&str, &[u8])> = vec![("export.data", data.as_bytes())];
    all.extend(files);
    found(zip_of(&all))
}

fn bitwarden_with(items: &Value, files: &[(&str, &[u8])]) -> Found {
    let data = json!({"encrypted": false, "items": items}).to_string();
    let mut all: Vec<(&str, &[u8])> = vec![("data.json", data.as_bytes())];
    all.extend(files);
    found(zip_of(&all))
}

/// A name and what is in it.
type File<'a> = (&'a str, &'a [u8]);

/// Every item, with the names and the contents of its files.
fn files(f: &Found) -> Vec<(&str, Vec<File<'_>>)> {
    f.items()
        .map(|i| {
            let files = i.attachments.iter().map(|a| (a.name.as_str(), a.content.bytes()));
            (i.title.as_str(), files.collect())
        })
        .collect()
}

#[test]
fn documents_and_attached_files_come_from_1password() {
    let items = json!([
        {"categoryUuid": "006", "overview": {"title": "Passport"}, "details": {
            "documentAttributes": {"fileName": "My scan.png", "documentId": "doc1", "decryptedSize": 4}}},
        {"categoryUuid": "001", "overview": {"title": "Shop"}, "details": {"sections": [{"fields": [
            {"title": "codes", "id": "x", "value": {"file": {"fileName": "codes.txt", "documentId": "doc2"}}},
            {"title": "lost", "id": "y", "value": {"file": {"fileName": "lost.txt", "documentId": "doc3"}}},
            {"title": "odd", "id": "z", "value": {"file": {"fileName": "odd.txt"}}}]}]}}]);
    let f = onepux_with(
        &items,
        &[
            ("files/doc1___My scan.png", b"scan"),
            ("files/doc2___codes.txt", b"1 2 3"),
            ("files/icon___icon.png", b"not of an item"),
        ],
    );
    let all = files(&f);
    assert_eq!(all[0], ("Passport", vec![("My scan.png", &b"scan"[..])]));
    assert_eq!(all[1], ("Shop", vec![("codes.txt", &b"1 2 3"[..])]));
    assert_eq!(
        (f.left_out.files, f.files()),
        (2, 2),
        "one is missing, one has no identifier"
    );
}

#[test]
fn attached_files_come_from_bitwarden_to_the_item_their_folder_names() {
    let items = json!([
        {"id": "1", "type": 1, "name": "Shop: \"old\""},
        {"id": "2", "type": 2, "name": "Twin"},
        {"id": "3", "type": 2, "name": "Twin"},
        {"id": "4", "type": 2, "name": "By identifier"}]);
    let f = bitwarden_with(
        &items,
        &[
            ("attachments/Shop_ _old_/codes.txt", b"1"),
            ("attachments/Shop_ _old_/../../up.txt", b"2"),
            ("attachments/Twin/a.txt", b"3"),
            ("attachments/4/b.txt", b"4"),
            ("attachments/stray.txt", b"5"),
        ],
    );
    let all = files(&f);
    assert_eq!(all[0].1, [("_.._up.txt", &b"2"[..]), ("codes.txt", b"1")]);
    assert!(
        all[1].1.is_empty() && all[2].1.is_empty(),
        "nobody can tell which of the two"
    );
    assert_eq!(all[3].1, [("b.txt", &b"4"[..])]);
    assert_eq!(all[4], ("Twin", vec![("a.txt", &b"3"[..])]));
    assert_eq!((all.len(), f.left_out.files), (5, 1));
}

#[test]
fn a_file_too_large_is_left_out_and_said() {
    let items = json!([{"id": "1", "type": 2, "name": "n"}]);
    let (large, fits) = (vec![0; MAX_FILE + 1], vec![0; MAX_FILE]);
    let f = bitwarden_with(
        &items,
        &[
            ("attachments/1/a", &large),
            ("attachments/1/b", &fits),
            ("attachments/1/c", &fits),
            ("attachments/1/d", &fits),
        ],
    );
    assert_eq!(
        (f.files(), f.left_out.files),
        (2, 2),
        "and all together they have a limit"
    );
}

#[test]
fn an_item_that_is_there_gets_the_files_it_lacks_once() {
    let items = json!([{"id": "1", "type": 2, "name": "n", "notes": "x"}]);
    let with = || bitwarden_with(&items, &[("attachments/1/a.txt", b"a"), ("attachments/1/b.txt", b"b")]);
    let mut data = VaultData::new("me");
    let into = data.vaults[0].id.clone();
    let without = bitwarden_with(&items, &[]);
    assert_eq!(add(&mut data, without, &into, true).items, 1);
    data.items[0]
        .attachments
        .push(Attachment::new("renamed.txt", b"a".to_vec()));
    let added = add(&mut data, with(), &into, true);
    assert_eq!((added.already, added.files, added.no_room), (1, 1, 0));
    assert_eq!(data.items[0].attachments.len(), 2);
    assert_eq!(add(&mut data, with(), &into, true).files, 0);

    let full = MAX_TOTAL - data.attached();
    data.items[0].attachments.push(Attachment::new("full", vec![0; full]));
    data.items[0].attachments.remove(1);
    data.items[0]
        .attachments
        .push(Attachment::new("one more byte", vec![1]));
    let added = add(&mut data, with(), &into, true);
    assert_eq!((added.files, added.no_room), (0, 1));
}
