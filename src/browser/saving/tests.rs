//! The rules for saving a login, one by one, with stand-ins for the hub's requests and for the person.

use super::*;
use crate::browser::protocol::Question;
use std::sync::mpsc::Receiver;

const PAGE: &str = "https://www.example.com";

type Asked = (Incoming<Browser>, Receiver<Response>);

fn ask_on(page: &str, username: &str, password: &str) -> Asked {
    let peer = PeerInfo {
        pid: 100,
        path: "/Applications/Scrigno.app/Contents/MacOS/scrigno".into(),
        session: 1,
        requester_path: "/Applications/Dia.app/Contents/MacOS/Dia".into(),
        requester_exe: Some([1; 32]),
        chain: vec![],
        is_scrigno: true,
    };
    let question = Question {
        page: Address::page(page).unwrap(),
        want: vec![],
        login: None,
        passkey: None,
        save: Some(Typed {
            username: username.into(),
            password: password.into(),
        }),
    };
    Incoming::for_test(question, peer)
}

fn ask(username: &str, password: &str) -> Asked {
    ask_on(PAGE, username, password)
}

fn login(id: &str, username: &str, url: &str) -> Item {
    let mut i = Item::new(Category::Login, "v");
    i.id = id.into();
    i.title = id.to_uppercase();
    i.username = username.into();
    i.password = "old".into();
    i.urls = vec![url.into()];
    i
}

fn vault(items: Vec<Item>) -> (Saving, Session) {
    let mut data = VaultData::new("t");
    data.items = items;
    (Saving::default(), Session::ephemeral(data))
}

fn save(id: &str, username: &str) -> Choice {
    Choice::Save {
        id: id.into(),
        username: username.into(),
    }
}

fn proposed(username: &str, items: &[Item]) -> Vec<String> {
    let (mut b, s) = vault(items.to_vec());
    let (inc, _rx) = ask(username, "new");
    b.intake(vec![inc], &s.data);
    b.front().unwrap().targets.iter().map(|t| t.id.clone()).collect()
}

#[test]
fn a_new_login_is_kept_only_once_the_person_says_so() {
    let (mut b, mut s) = vault(vec![]);
    let (inc, rx) = ask("anna", "s3cret");
    assert!(b.intake(vec![inc], &s.data).is_empty());
    assert!(b.is_waiting() && rx.try_recv().is_err() && s.data.items.is_empty());
    let o = b.decide(save("", " anna@example.com "), &mut s);
    let r = rx.try_recv().unwrap();
    assert!(r.ok && r.code.is_empty() && r.password.is_none());
    let i = &s.data.items[0];
    assert_eq!(
        (i.title.as_str(), i.username.as_str()),
        ("example.com", "anna@example.com")
    );
    assert_eq!((i.password.as_str(), &i.urls[..]), ("s3cret", &[PAGE.to_string()][..]));
    assert_eq!(i.vault, s.data.vaults[0].id);
    assert_eq!(o.lines[0].outcome, outcome::ALLOWED);
    assert!(!format!("{o:?}", o = o.lines).contains("s3cret"));
}

#[test]
fn a_changed_password_takes_the_place_of_the_old_one_which_stays_in_the_history() {
    let (mut b, mut s) = vault(vec![login("a", "anna", PAGE)]);
    let (inc, rx) = ask("Anna", "new");
    b.intake(vec![inc], &s.data);
    b.decide(save("a", "Anna"), &mut s);
    assert!(rx.try_recv().unwrap().ok);
    let i = &s.data.items[0];
    assert_eq!((i.username.as_str(), i.password.as_str()), ("anna", "new"));
    assert_eq!(i.password_history[0].1, "old");
    assert_eq!(s.data.items.len(), 1);
}

#[test]
fn the_login_proposed_is_the_one_of_that_name_or_a_new_one() {
    let items = [
        login("a", "anna", "example.com"),
        login("b", "bruno", "https://example.com/login"),
        login("elsewhere", "anna", "https://example.org"),
        login("sub", "anna", "https://mail.example.com"),
    ];
    assert_eq!(proposed("BRUNO", &items), ["b", "a", ""]);
    assert_eq!(proposed("carla", &items), ["", "a", "b"]);
    assert_eq!(proposed("", &items), ["", "a", "b"], "nobody can tell which");
    assert_eq!(proposed("", &items[..1]), ["a", ""], "the only one there is");
    assert_eq!(proposed("anna", &items[2..]), [""]);
    let mut gone = login("a", "anna", PAGE);
    gone.trashed_at = Some(1);
    assert_eq!(proposed("anna", &[gone]), [""]);
}

#[test]
fn a_password_the_vault_has_already_is_told_to_the_person_alone() {
    let (mut b, mut s) = vault(vec![login("a", "anna", PAGE)]);
    let (inc, rx) = ask("anna", "old");
    b.intake(vec![inc], &s.data);
    assert!(b.front().unwrap().targets[0].same);
    assert!(rx.try_recv().is_err(), "whoever asks must not learn it was right");
    let before = s.data.items.clone();
    b.decide(save("a", "anna"), &mut s);
    assert!(rx.try_recv().unwrap().ok);
    assert_eq!(s.data.items, before);
}

#[test]
fn a_login_without_a_username_gets_the_one_typed() {
    let (mut b, mut s) = vault(vec![login("a", "", PAGE)]);
    let (inc, _rx) = ask("", "new");
    b.intake(vec![inc], &s.data);
    b.decide(save("a", "anna"), &mut s);
    assert_eq!(s.data.items[0].username, "anna");
}

#[test]
fn a_refusal_lasts_a_while_and_only_there() {
    let (mut b, mut s) = vault(vec![]);
    let (inc, rx) = ask("anna", "x");
    b.intake(vec![inc], &s.data);
    let o = b.decide(Choice::Deny, &mut s);
    assert_eq!(o.lines[0].outcome, outcome::REFUSED);
    assert!(!o.lines[0].detail.contains("example.com"), "an address with no login");
    assert_eq!(rx.try_recv().unwrap().code, "denied");
    let (inc, rx) = ask("anna", "x");
    assert!(b.intake(vec![inc], &s.data).is_empty(), "not written down again");
    assert_eq!(rx.try_recv().unwrap().code, "denied");
    let (inc, _rx) = ask_on("https://example.org", "anna", "x");
    b.intake(vec![inc], &s.data);
    assert!(b.is_waiting());
    assert!(s.data.items.is_empty());
}

#[test]
fn only_the_real_program_is_heard_and_a_locked_vault_answers_so() {
    let (mut b, s) = vault(vec![]);
    let (mut inc, rx) = ask("anna", "x");
    inc.peer.is_scrigno = false;
    b.intake(vec![inc], &s.data);
    assert!(!b.is_waiting());
    assert_eq!(rx.try_recv().unwrap().code, "stranger");
    let (inc, rx) = ask("anna", "x");
    b.intake(vec![inc], &s.data);
    b.lock();
    assert!(!b.is_waiting());
    assert_eq!(rx.try_recv().unwrap().code, "locked");
}

#[test]
fn a_browser_that_hangs_up_or_a_person_who_does_not_answer_ends_it() {
    let (mut b, s) = vault(vec![]);
    let (inc, _rx) = ask("anna", "x");
    let gone = inc.gone_flag();
    b.intake(vec![inc], &s.data);
    gone.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(b.expire()[0].outcome, outcome::UNANSWERED);
    let (inc, rx) = ask("anna", "x");
    b.intake(vec![inc], &s.data);
    assert_eq!(rx.try_recv().unwrap().code, "denied", "it counts as a refusal");
    let (mut inc, rx) = ask_on("https://example.org", "anna", "x");
    inc.deadline = std::time::Instant::now();
    b.intake(vec![inc], &s.data);
    assert_eq!(b.expire().len(), 1);
    assert_eq!(rx.try_recv().unwrap().code, "timeout");
}

#[test]
fn a_login_deleted_meanwhile_is_not_reported_as_saved() {
    let (mut b, mut s) = vault(vec![login("a", "anna", PAGE)]);
    let (inc, rx) = ask("anna", "new");
    b.intake(vec![inc], &s.data);
    s.data.items.clear();
    let o = b.decide(save("a", "anna"), &mut s);
    assert!(o.trouble.is_some());
    assert_eq!(rx.try_recv().unwrap().code, NOT_SAVED);
}
