//! Files attached to an item: saved with it or not at all, within the limits, and safe from earlier versions.

use super::*;
use crate::vault::{Attachment, MAX_FILE, MAX_TOTAL};

const PASSWORD: &str = "una password lunga";

fn vault(name: &str) -> (PathBuf, Session, String) {
    let dir = test_dir(name);
    let mut s = Session::create_in(&dir, "a", PASSWORD).unwrap();
    with_login(&mut s, "x", "pw");
    s.save().unwrap();
    let id = s.data.items[0].id.clone();
    (dir, s, id)
}

fn file(name: &str, size: usize) -> Attachment {
    Attachment::new(name, vec![7; size])
}

#[test]
fn a_file_is_saved_with_its_item_in_a_format_earlier_versions_refuse() {
    let (dir, mut s, id) = vault("attached");
    let format = || read_envelope(&dir)["format"].as_u64().unwrap();
    assert_eq!(format(), 2);
    assert_eq!(
        s.attach(&id, vec![file("a.pdf", 3), file("b.pdf", 0)]).unwrap(),
        ["a.pdf", "b.pdf"]
    );
    assert_eq!(format(), 5);
    let copy = s.backup_to(&dir.join("backups")).unwrap();
    assert!(s.can_open(&std::fs::read_to_string(copy).unwrap()));
    let sk = s.secret_key.clone();
    drop(s);
    let mut s = Session::unlock_in(&dir, PASSWORD, &sk, false).unwrap();
    let names: Vec<_> = s.data.items[0].attachments.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["a.pdf", "b.pdf"]);
    assert_eq!(s.data.items[0].attachments[0].content.bytes(), [7, 7, 7]);

    // the same file again is not a second one; a copy of the item has files of its own
    assert!(s.attach(&id, vec![file("a.pdf", 3)]).unwrap().is_empty());
    let copy = s.data.items[0].duplicate();
    assert_eq!(copy.attachments.len(), 2);
    assert_ne!(copy.attachments[0].id, s.data.items[0].attachments[0].id);

    let gone = s.data.items[0].attachments[0].id.clone();
    s.data.items[0].attachments.clear();
    s.save().unwrap();
    assert_eq!(format(), 2);
    assert!(s.data.removed.iter().any(|r| r.id == gone), "for a merge");
}

#[test]
fn what_does_not_fit_changes_nothing() {
    let (_, mut s, id) = vault("attached-limits");
    let why = s
        .attach(&id, vec![file("small", 1), file("large", MAX_FILE + 1)])
        .unwrap_err();
    assert!(why.contains("“large”"), "{why}");
    assert!(s.data.items[0].attachments.is_empty());
    for n in 0..MAX_TOTAL / MAX_FILE {
        s.attach(&id, vec![file(&format!("{n}"), MAX_FILE)]).unwrap();
    }
    let left = MAX_TOTAL - s.data.attached();
    assert!(
        s.attach(&id, vec![file("more", left + 1)])
            .unwrap_err()
            .contains("in all")
    );
    assert_eq!(s.attach(&id, vec![file("more", left)]).unwrap(), ["more"]);
    assert!(s.attach("gone", vec![file("a", 1)]).is_err());
}

#[test]
fn a_file_that_cannot_be_saved_is_not_attached() {
    let (dir, mut s, id) = vault("attached-unsaved");
    let updated = s.data.items[0].updated;
    std::fs::write(vault_path_in(&dir), "changed by another").unwrap();
    assert!(s.attach(&id, vec![file("a.pdf", 3)]).is_err());
    assert!(s.data.items[0].attachments.is_empty());
    assert_eq!(s.data.items[0].updated, updated);
}
