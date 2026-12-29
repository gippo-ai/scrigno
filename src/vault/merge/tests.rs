//! The rules of a merge one by one, and what must hold whatever the two copies are.

use super::*;
use crate::vault::{Attachment, Category, Passkey, RecoveryInfo};
use proptest::prelude::*;

fn vault() -> VaultData {
    let mut data = VaultData::new("a");
    data.vaults[0].id = "personal".into();
    data
}

fn login(id: &str, password: &str, changed: i64) -> Item {
    let mut i = Item::new(Category::Login, "personal");
    i.id = id.into();
    i.title = format!("{id} {password}");
    i.password = password.into();
    (i.created, i.updated) = (0, changed);
    i
}

fn passkey(id: &str, created: i64) -> Passkey {
    Passkey {
        id: id.into(),
        rp_id: "example.com".into(),
        user_handle: "anna".into(),
        user_name: String::new(),
        display_name: String::new(),
        private_key: String::new(),
        created,
        replaced: false,
    }
}

fn file(id: &str, added: i64) -> Attachment {
    let mut a = Attachment::new(&format!("{id}.txt"), id.into());
    (a.id, a.added) = (id.into(), added);
    a
}

fn gone(id: &str, at: i64) -> Removed {
    Removed { id: id.into(), at }
}

/// The items by identifier, as they would be written.
fn items(data: &VaultData) -> Vec<String> {
    let mut all: Vec<_> = data.items.iter().map(|i| serde_json::to_string(i).unwrap()).collect();
    all.sort();
    all
}

#[test]
fn each_copy_gets_what_the_other_has() {
    let (mut a, mut b) = (vault(), vault());
    a.items = vec![
        login("both", "old", 1),
        login("mine", "x", 1),
        login("newer here", "2", 9),
    ];
    b.items = vec![
        login("both", "new", 5),
        login("theirs", "y", 1),
        login("newer here", "1", 2),
    ];
    (a.revision, b.revision) = (4, 7);
    let (m, report) = merge(&a, &b);
    assert_eq!(report.added, ["theirs y"]);
    assert_eq!(report.replaced, ["both new"]);
    assert_eq!(report.kept, ["newer here 2"]);
    assert!(report.removed.is_empty() && report.changes);
    assert_eq!(m.items[0].password, "new");
    assert_eq!(m.items[0].password_history, [(5, "old".to_string())]);
    assert_eq!(m.items[2].password_history, [(9, "1".to_string())]);
    assert_eq!(m.revision, 7);

    let (_, again) = merge(&m, &b);
    assert!(!again.changes, "{again:?}");
}

#[test]
fn a_change_the_date_does_not_show_counts() {
    // starred here after the other copy edited the password: `updated` alone would say the other is newer
    let (mut a, mut b) = (vault(), vault());
    a.items = vec![login("i", "p", 1)];
    (a.items[0].favorite, a.items[0].touched) = (true, 9);
    b.items = vec![login("i", "p", 5)];
    let (m, report) = merge(&a, &b);
    assert!(m.items[0].favorite && report.kept.len() == 1 && !report.changes);
}

#[test]
fn a_deletion_reaches_the_other_copy_unless_it_was_changed_since() {
    let (mut a, mut b) = (vault(), vault());
    a.items = vec![login("untouched", "", 3), login("edited", "", 8)];
    b.removed = vec![gone("untouched", 5), gone("edited", 5)];
    let (m, report) = merge(&a, &b);
    assert_eq!(report.removed, ["untouched "]);
    assert_eq!(m.items.len(), 1);
    assert_eq!(m.removed, [gone("untouched", 5)], "for a third copy");
    // the other way round: what is deleted here is not brought back
    let (m, report) = merge(&b, &a);
    assert_eq!((m.items.len(), report.added), (1, vec!["edited ".to_string()]));
}

#[test]
fn passkeys_of_both_stay_and_a_deleted_one_goes() {
    let (mut a, mut b) = (vault(), vault());
    a.items = vec![login("i", "", 9)];
    a.items[0].passkeys = vec![passkey("first", 1), passkey("here", 3)];
    a.removed = vec![gone("deleted", 6)];
    b.items = vec![login("i", "", 5)];
    b.items[0].passkeys = vec![passkey("first", 1), passkey("deleted", 2), passkey("there", 4)];
    for m in [merge(&a, &b).0, merge(&b, &a).0] {
        let all: Vec<_> = m.items[0]
            .passkeys
            .iter()
            .map(|p| (p.id.as_str(), p.replaced))
            .collect();
        assert_eq!(
            all,
            [("first", true), ("here", true), ("there", false)],
            "the newest is in use"
        );
    }
}

#[test]
fn files_of_both_stay_and_a_deleted_one_goes() {
    let (mut a, mut b) = (vault(), vault());
    a.items = vec![login("i", "", 9)];
    a.items[0].attachments = vec![file("first", 1), file("here", 3)];
    a.removed = vec![gone("deleted", 6)];
    b.items = vec![login("i", "", 5)];
    b.items[0].attachments = vec![file("first", 1), file("deleted", 2), file("there", 4)];
    for m in [merge(&a, &b).0, merge(&b, &a).0] {
        let all: Vec<_> = m.items[0].attachments.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(all, ["first.txt", "here.txt", "there.txt"]);
    }
}

#[test]
fn vaults_take_the_last_name_and_go_only_when_empty() {
    let (mut a, mut b) = (vault(), vault());
    a.vaults[0].name = "Home".into();
    a.vaults[0].touched = 4;
    for id in ["empty", "used"] {
        a.add_vault(id);
        a.vaults.last_mut().unwrap().id = id.into();
    }
    a.items = vec![login("i", "", 9)];
    a.items[0].vault = "used".into();
    b.removed = vec![gone("empty", 5), gone("used", 5)];
    for (m, vaults) in [(merge(&a, &b), 1), (merge(&b, &a), 2)] {
        let names: Vec<_> = m.0.vaults.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Home", "used"]);
        assert_eq!(m.1.vaults, vaults);
    }
    // never none
    let (mut a, mut b) = (vault(), vault());
    b.vaults[0].id = "other".into();
    a.removed = vec![gone("other", 5)];
    b.removed = vec![gone("personal", 5)];
    let (m, w) = (merge(&a, &b).0, merge(&b, &a).0);
    assert_eq!((m.vaults.len(), &m.vaults[0].id), (1, &w.vaults[0].id));
}

#[test]
fn logs_are_joined_and_the_newest_recovery_set_is_kept() {
    let line = |time| ActivityEntry {
        time,
        process: "ssh".into(),
        key: "k".into(),
        outcome: "allowed".into(),
        detail: String::new(),
    };
    let set = |created| RecoveryInfo {
        set: "abcdef".into(),
        threshold: 2,
        total: 3,
        created,
    };
    let (mut a, mut b) = (vault(), vault());
    a.ssh_activity = vec![line(1), line(3)];
    b.ssh_activity = (1..=ACTIVITY_KEEP as i64 + 1).map(line).collect();
    b.recovery = Some(set(5));
    b.settings.clear_clipboard = !a.settings.clear_clipboard;
    let (m, _) = merge(&a, &b);
    assert_eq!(m.ssh_activity.len(), ACTIVITY_KEEP);
    assert!(m.ssh_activity.windows(2).all(|w| w[0].time < w[1].time) && m.ssh_activity[0].time == 2);
    assert_eq!(m.recovery, Some(set(5)));
    a.recovery = Some(set(8));
    let (m, _) = merge(&a, &b);
    assert_eq!(m.recovery, Some(set(8)));
    assert_eq!(
        m.settings.clear_clipboard, a.settings.clear_clipboard,
        "settings stay those here"
    );
}

prop_compose! {
    fn some_item()(
        id in 0..4u8,
        password in "[ab]{0,2}",
        (updated, touched) in (0..8i64, 0..8i64),
        trashed in proptest::option::of(0..8i64),
        old in proptest::collection::btree_set((0..8i64, "[ab]{1,2}"), 0..4),
        passkeys in proptest::collection::btree_map(0..3u8, any::<bool>(), 0..3),
        files in proptest::collection::btree_set(0..3u8, 0..3),
        favorite in any::<bool>(),
    ) -> Item {
        let mut i = login(&format!("i{id}"), &password, updated);
        (i.touched, i.trashed_at, i.favorite) = (touched, trashed, favorite);
        // newest first, as every place that writes one leaves it
        i.password_history = old.into_iter().collect();
        i.password_history.sort_by_key(|(at, _)| Reverse(*at));
        i.passkeys = passkeys
            .into_iter()
            .map(|(n, replaced)| {
                let mut p = passkey(&format!("i{id}p{n}"), i64::from(n));
                p.replaced = replaced;
                p
            })
            .collect();
        i.attachments = files.into_iter().map(|n| file(&format!("i{id}a{n}"), i64::from(n))).collect();
        i
    }
}

prop_compose! {
    fn some_vault()(
        all in proptest::collection::vec(some_item(), 0..5),
        removed in proptest::collection::btree_map("i[0-3]([ap][0-2])?", 0..8i64, 0..5),
    ) -> VaultData {
        let mut data = vault();
        for i in all {
            if data.items.iter().all(|other| other.id != i.id) {
                data.items.push(i);
            }
        }
        let there = ids(&data);
        let removed = removed.into_iter().filter(|(id, _)| !there.contains(id));
        data.removed = removed.map(|(id, at)| gone(&id, at)).collect();
        limit(&mut data.removed);
        data
    }
}

proptest! {
    #[test]
    fn both_computers_end_with_the_same_items(a in some_vault(), b in some_vault()) {
        let (here, there) = (merge(&a, &b).0, merge(&b, &a).0);
        prop_assert_eq!(items(&here), items(&there));
        prop_assert_eq!(&here.removed, &there.removed);
        // and merging again, with either, changes nothing more
        for other in [&a, &b, &there] {
            let (again, report) = merge(&here, other);
            prop_assert_eq!(items(&again), items(&here));
            prop_assert!(!report.changes);
        }
        // one that has not merged yet gets there from the result alone
        prop_assert_eq!(items(&merge(&b, &here).0), items(&here));
    }

    #[test]
    fn nothing_goes_without_having_been_deleted(a in some_vault(), b in some_vault()) {
        let m = merge(&a, &b).0;
        let deleted = |id: &str| a.removed.iter().chain(&b.removed).any(|r| r.id == id);
        for i in a.items.iter().chain(&b.items) {
            let Some(now) = m.items.iter().find(|n| n.id == i.id) else {
                prop_assert!(deleted(&i.id));
                continue;
            };
            prop_assert!(
                i.password.is_empty()
                    || now.password == i.password
                    || now.password_history.iter().any(|(_, old)| *old == i.password)
            );
            for p in &i.passkeys {
                prop_assert!(deleted(&p.id) || now.passkeys.iter().any(|n| n.id == p.id));
            }
            for f in &i.attachments {
                prop_assert!(deleted(&f.id) || now.attachments.iter().any(|n| n == f));
            }
        }
    }
}
