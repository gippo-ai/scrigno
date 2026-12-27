//! Merging copies of the file as two computers leave them.

use super::*;
use crate::vault::backup;

const PASSWORD: &str = "una password lunga";

fn kept(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("vault.scrigno.before-merge-")
        })
        .collect();
    all.sort();
    all
}

fn titles(s: &Session) -> Vec<&str> {
    let mut all: Vec<_> = s.data.items.iter().map(|i| i.title.as_str()).collect();
    all.sort_unstable();
    all
}

#[test]
fn two_computers_that_both_saved_lose_nothing() {
    let dir = test_dir("merge-conflict");
    let mut a = Session::create_in(&dir, "a@example.com", PASSWORD).unwrap();
    with_login(&mut a, "shared", "uno");
    with_login(&mut a, "to delete", "x");
    a.save().unwrap();
    let key = a.secret_key.clone();
    let mut b = Session::unlock_in(&dir, PASSWORD, &key, false).unwrap();
    assert!(b.conflicting_copy().is_none(), "it is the file this session read");

    with_login(&mut a, "from a", "due");
    a.data.items.retain(|i| i.title != "to delete");
    a.save().unwrap();
    let theirs = std::fs::read(vault_path_in(&dir)).unwrap();
    with_login(&mut b, "from b", "tre");
    assert!(b.save().is_err(), "without asking, nothing is overwritten");

    let copy = b.conflicting_copy().expect("the file is of this vault");
    let preview = b.preview_merge(&copy);
    assert_eq!((preview.added.len(), preview.removed.len()), (1, 1));
    assert_eq!(
        titles(&b),
        ["from b", "shared", "to delete"],
        "a preview changes nothing"
    );
    assert_eq!(b.merge(&copy).unwrap(), preview);
    assert_eq!(titles(&b), ["from a", "from b", "shared"]);
    b.save().expect("the session goes on as usual");

    // both versions are kept, and they open
    let kept = kept(&dir);
    assert_eq!(kept.len(), 2);
    assert_eq!(std::fs::read(&kept[0]).unwrap(), theirs);
    assert_eq!(b.read_copy(&kept[1]).unwrap().data.items.len(), 3);

    // the other computer takes the result
    let copy = a.conflicting_copy().unwrap();
    a.merge(&copy).unwrap();
    assert_eq!(titles(&a), titles(&b));
    drop((a, b));
    let again = Session::unlock_in(&dir, PASSWORD, &key, false).unwrap();
    assert_eq!(again.data.items.len(), 3);
    assert!(again.rollback.is_none());
}

#[test]
fn a_copy_carried_by_hand_is_merged_and_not_dated_today() {
    let (dir, other) = (test_dir("merge-by-hand"), test_dir("merge-by-hand-other"));
    let mut a = Session::create_in(&dir, "a@example.com", PASSWORD).unwrap();
    let key = a.secret_key.clone();
    std::fs::copy(vault_path_in(&dir), vault_path_in(&other)).unwrap();
    let mut b = Session::unlock_in(&other, PASSWORD, &key, false).unwrap();
    with_login(&mut b, "from b", "x");
    b.save().unwrap();
    // as if it had been saved long ago
    b.data.items[0].touched = 5;
    b.saved = Saved::of(&b.data);
    b.save().unwrap();

    let copy = a.read_copy(&vault_path_in(&other)).unwrap();
    assert!(a.preview_merge(&copy).changes);
    a.merge(&copy).unwrap();
    assert_eq!((a.data.items[0].touched, kept(&dir).len()), (5, 1));
    assert_eq!(a.data.revision, b.data.revision + 1);
    assert!(!a.preview_merge(&copy).changes);
}

#[test]
fn only_a_copy_under_the_same_keys_is_read() {
    let (dir, other) = (test_dir("merge-refused"), test_dir("merge-refused-other"));
    let mut a = Session::create_in(&dir, "a@example.com", PASSWORD).unwrap();
    Session::create_in(&other, "a@example.com", PASSWORD).unwrap();
    let why = |r: Result<Copy, String>| r.err().expect("refused");
    assert!(why(a.read_copy(&vault_path_in(&other))).contains("another account"));
    assert!(why(a.read_copy(&dir.join("missing"))).contains("cannot be read"));

    let old = dir.join("old");
    std::fs::copy(vault_path_in(&dir), &old).unwrap();
    let mut env = read_envelope(&dir);
    env["data"]["data"] = env["keyset"]["data"].clone();
    std::fs::write(dir.join("damaged"), env.to_string()).unwrap();
    assert!(why(a.read_copy(&dir.join("damaged"))).contains("Damaged"));
    a.change_password("un'altra password lunga").unwrap();
    assert!(why(a.read_copy(&old)).contains("other keys"));
}

#[test]
fn a_merge_that_cannot_be_done_changes_nothing() {
    let dir = test_dir("merge-not-done");
    let mut a = Session::create_in(&dir, "a@example.com", PASSWORD).unwrap();
    let key = a.secret_key.clone();
    let mut b = Session::unlock_in(&dir, PASSWORD, &key, false).unwrap();
    with_login(&mut a, "from a", "x");
    a.save().unwrap();
    let copy = b.conflicting_copy().unwrap();
    // a third version arrives between the preview and the answer
    with_login(&mut a, "from a, later", "x");
    a.save().unwrap();
    let on_disk = std::fs::read(vault_path_in(&dir)).unwrap();
    assert!(b.merge(&copy).unwrap_err().contains("changed again"));
    // an older vault that waits for confirmation takes nothing
    let copy = b.conflicting_copy().unwrap();
    b.rollback = Some(Rollback { seen: 9, found: 1 });
    assert!(b.merge(&copy).is_err() && b.conflicting_copy().is_none());
    b.rollback = None;
    b.data.revision = u64::MAX;
    assert!(b.merge(&copy).is_err(), "it cannot be saved");
    assert!(b.data.items.is_empty() && b.data.revision == u64::MAX);
    assert_eq!(std::fs::read(vault_path_in(&dir)).unwrap(), on_disk);
}

#[test]
fn a_save_that_fails_marks_nothing() {
    let dir = test_dir("marks-undone");
    let mut s = Session::create_in(&dir, "a@example.com", PASSWORD).unwrap();
    with_login(&mut s, "one", "x");
    s.save().unwrap();
    let marks = (s.data.items[0].touched, s.data.removed.len());
    assert!(marks.0 > 0);
    s.data.items[0].touched = 1;
    s.saved = Saved::of(&s.data);
    s.data.items[0].favorite = true;
    s.data.add_vault("Work");
    let blocked = s.dir.clone();
    s.dir = vault_path_in(&dir);
    assert!(s.save_inner().is_err());
    assert_eq!((s.data.items[0].touched, s.data.vaults[1].touched), (1, 0));
    s.dir = blocked;
    s.save().unwrap();
    assert!(s.data.items[0].touched > 1 && s.data.vaults[1].touched > 0);
    // a backup is a copy like any other
    let folder = dir.join("backups");
    s.backup_to(&folder).unwrap();
    let copy = s.read_copy(&backup::list(&folder)[0].path).unwrap();
    assert!(!s.preview_merge(&copy).changes);
}
