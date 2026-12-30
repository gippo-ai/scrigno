//! The rules for passkeys, one by one, with stand-ins for the hub's requests and for the person.

use super::*;
use crate::browser::protocol::Question;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::sync::mpsc::Receiver;

const PAGE: &str = "https://login.example.com";
const SITE: &str = "example.com";

type Asked = (Incoming<Browser>, Receiver<Response>);

fn ask(page: &str, verify: bool, kind: Kind) -> Asked {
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
        passkey: Some(Ceremony {
            rp_id: SITE.into(),
            challenge: b"challenge".to_vec(),
            verify: if verify { Verify::Required } else { Verify::Preferred },
            kind,
        }),
        keep: None,
        details: None,
    };
    Incoming::for_test(question, peer)
}

fn create(name: &str, exclude: &[&str]) -> Kind {
    Kind::Create {
        user_handle: encode(name.as_bytes()),
        user_name: name.into(),
        display_name: String::new(),
        exclude: exclude.iter().map(|s| s.to_string()).collect(),
    }
}

fn get(allow: &[&str]) -> Kind {
    Kind::Get {
        allow: allow.iter().map(|s| s.to_string()).collect(),
    }
}

fn allow(id: &str) -> Choice {
    Choice::Allow {
        id: id.into(),
        verified: false,
    }
}

fn answer(rx: &Receiver<Response>) -> Response {
    rx.try_recv().expect("an answer was sent")
}

fn vault() -> (Passkeys, Session) {
    (Passkeys::default(), Session::ephemeral(VaultData::new("t")))
}

/// Make a passkey for `name` in a new login; returns its identifier and the public key.
fn made(b: &mut Passkeys, s: &mut Session, name: &str) -> (String, VerifyingKey) {
    let (inc, rx) = ask(PAGE, false, create(name, &[]));
    b.intake(vec![inc], &s.data);
    b.decide(allow(""), s);
    let made = answer(&rx).passkey.clone().expect("a passkey");
    let key = decode(made.public_key.as_deref().unwrap()).unwrap();
    (made.id, VerifyingKey::from_sec1_bytes(&key[26..]).unwrap())
}

fn flags(made: &Made) -> u8 {
    decode(&made.authenticator_data).unwrap()[32]
}

#[test]
fn a_passkey_is_made_kept_and_used_each_time_with_a_decision() {
    let (mut b, mut s) = vault();
    let (inc, rx) = ask(PAGE, false, create("anna", &[]));
    assert!(b.intake(vec![inc], &s.data).is_empty());
    assert!(b.is_waiting() && rx.try_recv().is_err());
    assert!(s.data.items.is_empty(), "nothing is made before the person decides");
    let o = b.decide(allow(""), &mut s);
    assert_eq!(o.lines[0].outcome, outcome::ALLOWED);
    let new = answer(&rx);
    let item = &s.data.items[0];
    assert_eq!((item.title.as_str(), item.username.as_str()), (SITE, "anna"));
    assert_eq!(item.urls, [PAGE]);
    let kept = item.passkeys[0].clone();
    let new = new.passkey.clone().unwrap();
    assert_eq!(kept.id, new.id);
    assert!(!format!("{new:?} {:?}", o.lines).contains(&kept.private_key));
    let public = decode(new.public_key.as_deref().unwrap()).unwrap();
    let public = VerifyingKey::from_sec1_bytes(&public[26..]).unwrap();

    for _ in 0..2 {
        let (inc, rx) = ask(PAGE, false, get(&[]));
        b.intake(vec![inc], &s.data);
        assert!(rx.try_recv().is_err(), "asked every time");
        assert_eq!(b.front().unwrap().accounts[0].name, "anna");
        b.decide(allow(&kept.id), &mut s);
        let r = answer(&rx).passkey.clone().unwrap();
        assert_eq!(r.user_handle.as_deref(), Some(encode(b"anna").as_str()));
        assert_eq!(flags(&r), 0x19, "present, and not said to be verified");
        let client = decode(&r.client_data).unwrap();
        assert!(String::from_utf8_lossy(&client).contains(r#""origin":"https://login.example.com""#));
        let message = [decode(&r.authenticator_data).unwrap(), Sha256::digest(&client).to_vec()].concat();
        let signature = Signature::from_der(&decode(r.signature.as_deref().unwrap()).unwrap()).unwrap();
        assert!(public.verify(&message, &signature).is_ok());
    }
}

#[test]
fn verification_is_stated_only_when_the_password_was_typed() {
    let (mut b, mut s) = vault();
    let (id, _) = made(&mut b, &mut s, "anna");
    let (inc, rx) = ask(PAGE, true, get(&[]));
    b.intake(vec![inc], &s.data);
    b.decide(allow(&id), &mut s);
    let r = answer(&rx);
    assert!(!r.ok && r.passkey.is_none(), "the window must have asked for it");
    for (required, verified, expected) in [(true, true, 0x1d), (false, true, 0x1d), (false, false, 0x19)] {
        let (inc, rx) = ask(PAGE, required, get(&[]));
        b.intake(vec![inc], &s.data);
        let id = id.clone();
        b.decide(Choice::Allow { id, verified }, &mut s);
        assert_eq!(flags(answer(&rx).passkey.as_ref().unwrap()), expected);
    }
}

#[test]
fn a_site_with_no_passkey_here_is_left_to_the_browser_and_not_written_down() {
    let (mut b, mut s) = vault();
    let (id, _) = made(&mut b, &mut s, "anna");
    let mut unused = |kind: Kind, s: &Session| {
        let (inc, rx) = ask(PAGE, false, kind);
        assert!(b.intake(vec![inc], &s.data).is_empty());
        assert!(!b.is_waiting());
        assert_eq!(answer(&rx).code, "not_found");
    };
    unused(get(&["AAAA"]), &s);
    s.data.items[0].passkeys[0].rp_id = "example.org".into();
    unused(get(&[]), &s);
    unused(get(&[&id]), &s);
    s.data.items[0].passkeys[0].rp_id = SITE.into();
    s.data.items[0].archived = true;
    unused(get(&[]), &s);
    s.data.items[0].archived = false;
    s.data.items[0].trashed_at = Some(1);
    unused(get(&[&id]), &s);
}

#[test]
fn a_refusal_lasts_a_while_and_the_browser_can_be_chosen_instead() {
    let (mut b, mut s) = vault();
    made(&mut b, &mut s, "anna");
    let (inc, rx) = ask(PAGE, false, get(&[]));
    b.intake(vec![inc], &s.data);
    assert!(b.decide(Choice::Browser, &mut s).lines.is_empty());
    assert_eq!(answer(&rx).code, USE_BROWSER);

    let (inc, rx) = ask(PAGE, false, get(&[]));
    b.intake(vec![inc], &s.data);
    assert_eq!(b.decide(Choice::Deny, &mut s).lines[0].outcome, outcome::REFUSED);
    assert_eq!(answer(&rx).code, "denied");
    let (inc, rx) = ask(PAGE, false, create("anna", &[]));
    b.intake(vec![inc], &s.data);
    assert_eq!(answer(&rx).code, "denied", "not asked again right away");
    let (inc, _rx) = ask("https://other.example.com", false, get(&[]));
    b.intake(vec![inc], &s.data);
    assert!(b.is_waiting(), "another page is another matter");
    b.lock();
    let (inc, _rx) = ask(PAGE, false, get(&[]));
    b.intake(vec![inc], &s.data);
    assert!(b.is_waiting(), "forgotten at lock");
}

#[test]
fn a_request_taken_back_is_not_a_refusal_unless_it_goes_on_and_on() {
    let (mut b, mut s) = vault();
    made(&mut b, &mut s, "anna");
    for n in 1..=CANCELS {
        let (inc, _rx) = ask(PAGE, false, get(&[]));
        let gone = inc.gone_flag();
        b.intake(vec![inc], &s.data);
        assert!(b.is_waiting(), "request {n} is asked");
        gone.store(true, std::sync::atomic::Ordering::SeqCst);
        b.expire();
        assert!(!b.is_waiting());
    }
    let (inc, rx) = ask(PAGE, false, get(&[]));
    b.intake(vec![inc], &s.data);
    assert_eq!(answer(&rx).code, "denied");
}

#[test]
fn nothing_is_made_for_a_page_that_left() {
    let (mut b, mut s) = vault();
    let (inc, rx) = ask(PAGE, false, create("anna", &[]));
    let gone = inc.gone_flag();
    b.intake(vec![inc], &s.data);
    gone.store(true, std::sync::atomic::Ordering::SeqCst);
    b.decide(allow(""), &mut s);
    assert!(s.data.items.is_empty() && rx.try_recv().is_err());
}

#[test]
fn a_site_that_names_a_passkey_kept_here_does_not_get_another() {
    let (mut b, mut s) = vault();
    let (id, _) = made(&mut b, &mut s, "anna");
    let (inc, rx) = ask(PAGE, false, create("anna", &[&id]));
    b.intake(vec![inc], &s.data);
    assert!(
        b.front().unwrap().exists && rx.try_recv().is_err(),
        "it learns nothing before a decision"
    );
    b.decide(allow(""), &mut s);
    assert_eq!(answer(&rx).code, EXISTS);
    assert_eq!(s.data.items.len(), 1);
}

#[test]
fn one_that_was_replaced_is_offered_last_and_is_the_accounts_again_when_the_newer_goes() {
    let (mut b, mut s) = vault();
    let (old, _) = made(&mut b, &mut s, "anna");
    let (new, _) = made(&mut b, &mut s, "anna");
    let mut offered = |kind| {
        let (inc, _rx) = ask(PAGE, false, kind);
        b.intake(vec![inc], &s.data);
        let ids: Vec<_> = b.front().unwrap().accounts.iter().map(|a| a.id.clone()).collect();
        b.lock();
        ids
    };
    assert_eq!(offered(get(&[])), [new.clone(), old.clone()]);
    assert_eq!(offered(get(&[&old, &new])), [new.clone(), old.clone()]);
    assert_eq!(offered(get(&[&old])), std::slice::from_ref(&old));
    let (inc, _rx) = ask(PAGE, false, get(&[]));
    b.intake(vec![inc], &s.data);
    let names: Vec<_> = b.front().unwrap().accounts.iter().map(|a| a.name.clone()).collect();
    assert_eq!(names, ["anna", "anna (the older one)"]);
    b.lock();

    let holder = s
        .data
        .items
        .iter()
        .find(|i| i.passkeys[0].id == new)
        .unwrap()
        .id
        .clone();
    s.data.remove_passkey(&holder, &new);
    let left: Vec<_> = s.data.items.iter().flat_map(|i| &i.passkeys).collect();
    assert_eq!(
        (left.len(), left[0].id.as_str(), left[0].replaced),
        (1, old.as_str(), false)
    );
}

#[test]
fn a_refusal_covers_what_the_same_page_has_waiting() {
    let (mut b, mut s) = vault();
    let asked: Vec<_> = [PAGE, "https://other.example.com", PAGE]
        .map(|page| ask(page, false, create("anna", &[])))
        .into();
    let (incoming, answers): (Vec<_>, Vec<_>) = asked.into_iter().unzip();
    b.intake(incoming, &s.data);
    assert_eq!(b.decide(Choice::Deny, &mut s).lines.len(), 1);
    assert_eq!(
        (answer(&answers[0]).code.as_str(), answer(&answers[2]).code.as_str()),
        ("denied", "denied")
    );
    assert_eq!(b.front().unwrap().page.to_string(), "https://other.example.com");
}

#[test]
fn a_request_nobody_answered_is_written_down_and_not_held_against_the_page() {
    let (mut b, mut s) = vault();
    made(&mut b, &mut s, "anna");
    for _ in 0..=CANCELS {
        let (mut inc, _rx) = ask(PAGE, false, get(&[]));
        inc.deadline = std::time::Instant::now();
        // the hub gives it up at the same moment
        inc.gone_flag().store(true, std::sync::atomic::Ordering::SeqCst);
        b.waiting.push_back(Waiting {
            ceremony: inc.question.passkey.clone().unwrap(),
            incoming: inc,
            accounts: vec![],
            exists: false,
        });
        let lines = b.expire();
        assert_eq!((lines.len(), lines[0].detail.contains("no answer in time")), (1, true));
    }
    assert!(b.refused.is_empty() && b.cancelled.is_empty());
}

#[test]
fn the_login_with_the_accounts_name_is_proposed_and_otherwise_a_new_one() {
    let (mut b, mut s) = vault();
    for (title, user, url) in [
        ("Work", "work", PAGE),
        ("Mine", "Anna", PAGE),
        ("Elsewhere", "anna", "https://example.org"),
    ] {
        let mut i = Item::new(Category::Login, "v");
        (i.title, i.username, i.urls) = (title.into(), user.into(), vec![url.into()]);
        s.data.items.push(i);
    }
    let mut offered = |name| {
        let (inc, _rx) = ask(PAGE, false, create(name, &[]));
        b.intake(vec![inc], &s.data);
        let titles: Vec<_> = b.front().unwrap().accounts.iter().map(|a| a.title.clone()).collect();
        b.lock();
        titles
    };
    assert_eq!(offered("anna"), ["Mine", "Work", "New login"]);
    assert_eq!(offered("carla"), ["New login", "Work", "Mine"]);

    let mine = s.data.items[1].id.clone();
    let (inc, _rx) = ask(PAGE, false, create("anna", &[]));
    b.intake(vec![inc], &s.data);
    b.decide(allow(&mine), &mut s);
    assert_eq!((s.data.items.len(), s.data.items[1].passkeys.len()), (3, 1));
}

#[test]
fn a_login_that_went_away_meanwhile_leaves_the_site_without_a_passkey() {
    let (mut b, mut s) = vault();
    let (inc, rx) = ask(PAGE, false, create("anna", &[]));
    b.intake(vec![inc], &s.data);
    let o = b.decide(allow("gone"), &mut s);
    assert!(o.trouble.is_some());
    assert_eq!(answer(&rx).code, NOT_SAVED);

    let (id, _) = made(&mut b, &mut s, "anna");
    let (inc, rx) = ask(PAGE, false, get(&[]));
    b.intake(vec![inc], &s.data);
    s.data.items.clear();
    assert!(b.decide(allow(&id), &mut s).trouble.is_some());
    assert!(!answer(&rx).ok);
}

#[test]
fn only_the_real_program_is_heard_and_only_so_many_wait() {
    let (mut b, mut s) = vault();
    made(&mut b, &mut s, "anna");
    let (mut inc, rx) = ask(PAGE, false, get(&[]));
    inc.peer.is_scrigno = false;
    b.intake(vec![inc], &s.data);
    assert_eq!(answer(&rx).code, "stranger");
    let mut asked: Vec<_> = (0..=MAX_WAITING).map(|_| ask(PAGE, false, get(&[]))).collect();
    let last = asked.pop().unwrap();
    let (first, _waiting): (Vec<_>, Vec<_>) = asked.into_iter().unzip();
    b.intake(first, &s.data);
    b.intake(vec![last.0], &s.data);
    assert_eq!(answer(&last.1).code, "busy");
}
