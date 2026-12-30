//! The rules for giving a card or a person's details, one by one, with stand-ins for the requests and for the person.

use super::*;
use crate::browser::protocol::Question;
use std::sync::mpsc::Receiver;

const PAGE: &str = "https://shop.example";

type Asked = (Incoming<Browser>, Receiver<Response>);

fn ask_on(page: &str, kinds: &[Detail]) -> Asked {
    let peer = PeerInfo {
        pid: 100,
        path: "/Applications/Scrigno.app/Contents/MacOS/scrigno".into(),
        session: 1,
        requester_path: "/Applications/Dia.app/Contents/MacOS/Dia".into(),
        requester_exe: Some([1; 32]),
        chain: vec![],
        is_scrigno: true,
    };
    let details = Details {
        kinds: kinds.to_vec(),
        part: None,
        framed: false,
    };
    let question = Question {
        page: Address::page(page).unwrap(),
        want: vec![],
        login: None,
        passkey: None,
        keep: None,
        details: details.check(),
    };
    Incoming::for_test(question, peer)
}

fn made(category: Category, id: &str, values: &[(crate::vault::Known, &str)]) -> Item {
    let mut i = Item::new(category, "v");
    i.id = id.into();
    i.title = id.to_uppercase();
    for (known, value) in values {
        i.fields.iter_mut().find(|f| known.matches(&f.label)).unwrap().value = (*value).into();
    }
    i
}

fn card(id: &str, expiry: &str) -> Item {
    let values = [
        (known::NUMBER, "4111 1111-1111 1111"),
        (known::EXPIRY, expiry),
        (known::SECURITY_CODE, "123"),
        (known::PIN, "98765"),
    ];
    made(Category::CreditCard, id, &values)
}

fn person(id: &str) -> Item {
    let values = [
        (known::FIRST_NAME, "Anna"),
        (known::LAST_NAME, "Rossi"),
        (known::ADDRESS, "Via Roma 1"),
        (known::POSTAL_CODE, "20121"),
        (known::CITY, "Milano"),
        (known::PROVINCE, "MI"),
        (known::COUNTRY, "IT"),
    ];
    made(Category::Identity, id, &values)
}

fn vault(items: Vec<Item>) -> VaultData {
    let mut data = VaultData::new("t");
    data.items = items;
    data
}

fn give(card: Option<&str>, person: Option<&str>) -> Choice {
    Choice::Give {
        card: card.map(Into::into),
        person: person.map(Into::into),
    }
}

fn got(r: &Response) -> Vec<(Detail, &str)> {
    r.details.iter().map(|g| (g.kind, g.text.as_str())).collect()
}

const CARD: [Detail; 3] = [Detail::Number, Detail::Expiry, Detail::Code];

#[test]
fn every_request_is_asked_and_the_page_gets_what_it_has_fields_for() {
    let data = vault(vec![card("visa", "8/29"), person("me")]);
    let mut b = Filling::default();
    for _ in 0..2 {
        let kinds = [
            Detail::City,
            Detail::Expiry,
            Detail::Number,
            Detail::City,
            Detail::Email,
        ];
        let (inc, rx) = ask_on(PAGE, &kinds);
        assert!(b.intake(vec![inc], &data).is_empty());
        assert!(rx.try_recv().is_err(), "an earlier yes says nothing about this one");
        let p = b.front().unwrap();
        assert_eq!(p.cards[0].gives, [Detail::Number, Detail::Expiry]);
        assert_eq!(p.people[0].gives, [Detail::City], "there is no email to give");
        assert_eq!(
            (p.cards[0].detail.as_str(), p.people[0].detail.as_str()),
            ("•••• 1111", "Anna Rossi, Milano")
        );
        let lines = b.decide(give(Some("visa"), Some("me")), &data);
        let r = rx.try_recv().unwrap();
        assert!(r.ok);
        let all = [
            (Detail::Number, "4111111111111111"),
            (Detail::Expiry, "08/2029"),
            (Detail::City, "Milano"),
        ];
        assert_eq!(got(&r), all);
        assert_eq!(lines[0].key, "VISA, ME › card number, expiry, city");
        assert!(lines[0].detail.contains(PAGE));
        assert!(!format!("{lines:?} {r:?}").contains("4111"));
    }
}

#[test]
fn only_what_is_picked_is_given() {
    let data = vault(vec![card("visa", "08/2029"), person("me")]);
    let kinds = [Detail::Code, Detail::First];
    let mut b = Filling::default();
    let mut answer = |choice| {
        let (inc, rx) = ask_on(PAGE, &kinds);
        b.intake(vec![inc], &data);
        b.decide(choice, &data);
        rx.try_recv().unwrap()
    };
    assert_eq!(got(&answer(give(Some("visa"), None))), [(Detail::Code, "123")]);
    assert_eq!(got(&answer(give(None, Some("me")))), [(Detail::First, "Anna")]);
    // identifiers the window did not offer, one of them of the other kind
    for (c, p) in [(None, None), (Some("me"), Some("visa")), (Some("other"), None)] {
        let r = answer(give(c, p));
        assert_eq!((r.ok, r.code.as_str(), r.details.len()), (false, NO_DETAILS, 0));
    }
}

#[test]
fn a_refusal_lasts_a_while_and_names_no_address() {
    let data = vault(vec![card("visa", "08/2029")]);
    let mut b = Filling::default();
    let (inc, rx) = ask_on(PAGE, &CARD);
    b.intake(vec![inc], &data);
    let lines = b.decide(Choice::Deny, &data);
    assert_eq!(rx.try_recv().unwrap().code, "denied");
    assert_eq!(lines[0].outcome, outcome::REFUSED);
    assert!(!format!("{lines:?}").contains("shop.example"));
    let (inc, rx) = ask_on(PAGE, &CARD);
    assert!(b.intake(vec![inc], &data).is_empty());
    assert_eq!(rx.try_recv().unwrap().code, "denied");
    let (inc, _rx) = ask_on("https://other.example", &CARD);
    b.intake(vec![inc], &data);
    assert!(b.is_waiting(), "another page is another matter");
    b.lock();
    let (inc, _rx) = ask_on(PAGE, &CARD);
    b.intake(vec![inc], &data);
    assert!(b.is_waiting(), "forgotten at lock");
}

#[test]
fn a_stranger_is_refused_and_a_browser_that_hangs_up_is_forgotten() {
    let data = vault(vec![card("visa", "08/2029")]);
    let mut b = Filling::default();
    let (mut inc, rx) = ask_on(PAGE, &CARD);
    inc.peer.is_scrigno = false;
    b.intake(vec![inc], &data);
    assert_eq!(rx.try_recv().unwrap().code, "stranger");
    let (inc, rx) = ask_on(PAGE, &CARD);
    b.intake(vec![inc], &data);
    b.lock();
    assert_eq!(rx.try_recv().unwrap().code, "locked");
}

#[test]
fn a_card_does_not_go_over_a_connection_that_is_not_encrypted() {
    let data = vault(vec![card("visa", "08/2029"), person("me")]);
    let mut b = Filling::default();
    let (inc, rx) = ask_on("http://shop.example", &CARD);
    b.intake(vec![inc], &data);
    assert_eq!(rx.try_recv().unwrap().code, INSECURE);
    let (inc, _rx) = ask_on("http://shop.example", &[Detail::Number, Detail::City]);
    b.intake(vec![inc], &data);
    let p = b.front().unwrap();
    assert!(p.is_card_refused() && p.cards.is_empty() && p.people.len() == 1);
    b.lock();
    for local in [
        "http://localhost:3000",
        "http://shop.localhost",
        "http://127.0.0.1:8080",
    ] {
        let (inc, _rx) = ask_on(local, &CARD);
        b.intake(vec![inc], &data);
        assert_eq!(b.front().unwrap().cards.len(), 1, "{local}");
        b.lock();
    }
}

#[test]
fn nothing_to_offer_is_said_without_a_window() {
    let mut gone = card("gone", "08/2029");
    gone.trashed_at = Some(1);
    let mut empty = person("empty");
    empty.fields.iter_mut().for_each(|f| f.value.clear());
    let data = vault(vec![gone, empty]);
    let mut b = Filling::default();
    let (inc, rx) = ask_on(PAGE, &[Detail::Number, Detail::City]);
    b.intake(vec![inc], &data);
    assert!(!b.is_waiting());
    assert_eq!(rx.try_recv().unwrap().code, NO_DETAILS);
}

#[test]
fn the_favourite_comes_first_and_an_expired_card_is_not_proposed() {
    let mut old = card("old", "01/2020");
    old.favorite = true;
    let (mut a, mut z) = (card("a", "08/2099"), card("z", "08/2099"));
    (a.updated, z.updated) = (1, 2);
    let all = offers(&vault(vec![a, z, old.clone()]), Category::CreditCard, &CARD);
    let ids: Vec<_> = all.iter().map(|o| (o.id.as_str(), o.expired)).collect();
    assert_eq!(ids, [("old", true), ("z", false), ("a", false)]);
    assert_eq!(proposed(&all).unwrap().id, "z");
    let only = offers(&vault(vec![old]), Category::CreditCard, &CARD);
    assert_eq!(proposed(&only).unwrap().id, "old");
}

#[test]
fn a_login_of_the_address_is_pointed_out() {
    let mut login = Item::new(Category::Login, "v");
    login.urls = vec!["shop.example/login".into()];
    let data = vault(vec![card("visa", "08/2029"), login]);
    for (page, there) in [(PAGE, true), ("https://sh0p.example", false)] {
        let mut b = Filling::default();
        let (inc, _rx) = ask_on(page, &CARD);
        b.intake(vec![inc], &data);
        assert_eq!(b.front().unwrap().has_login, there);
    }
}

#[test]
fn an_address_in_one_piece_goes_only_where_it_is_wanted_whole() {
    let value = |i: &Item, k| values::value(i, k);
    let parts = person("me");
    assert_eq!(value(&parts, Detail::Street).unwrap(), "Via Roma 1");
    assert_eq!(
        value(&parts, Detail::Address).unwrap(),
        "Via Roma 1\n20121 Milano MI\nIT"
    );
    let old = made(
        Category::Identity,
        "old",
        &[(known::ADDRESS, "Via Roma 1, 20121 Milano")],
    );
    assert_eq!(value(&old, Detail::Street), None);
    assert_eq!(value(&old, Detail::Address).unwrap(), "Via Roma 1, 20121 Milano");
    let data = vault(vec![made(
        Category::Identity,
        "old",
        &[
            (known::FIRST_NAME, "Anna"),
            (known::ADDRESS, "Via Roma 1, 20121 Milano"),
        ],
    )]);
    let offer = &offers(&data, Category::Identity, &[Detail::First, Detail::Street])[0];
    assert!(offer.in_one_piece && offer.gives == [Detail::First]);
}

#[test]
fn a_value_that_is_not_what_it_should_be_is_not_given() {
    for (number, there) in [("4111x", false), ("12", false), ("4111 1111 1111 1111", true)] {
        let i = made(Category::CreditCard, "c", &[(known::NUMBER, number)]);
        assert_eq!(values::value(&i, Detail::Number).is_some(), there, "{number}");
    }
    let i = made(Category::CreditCard, "c", &[(known::EXPIRY, "soon")]);
    assert_eq!(values::value(&i, Detail::Expiry), None);
}

mod hostile_input {
    use super::*;
    use proptest::prelude::*;

    fn kinds() -> impl Strategy<Value = Vec<Detail>> {
        const ALL: [Detail; 15] = [
            Detail::Number,
            Detail::Expiry,
            Detail::Code,
            Detail::Holder,
            Detail::First,
            Detail::Last,
            Detail::Full,
            Detail::Email,
            Detail::Phone,
            Detail::Street,
            Detail::Address,
            Detail::Postal,
            Detail::City,
            Detail::Province,
            Detail::Country,
        ];
        prop::collection::vec(prop::sample::select(ALL.to_vec()), 1..20)
    }

    proptest! {
        /// Whatever is asked for and whatever is in the vault, the page gets what the window named, never the PIN.
        #[test]
        fn what_is_given_is_what_the_window_named(kinds in kinds(), texts in prop::collection::vec("\\PC{0,20}", 8)) {
            let mut c = card("visa", "08/2029");
            let mut p = person("me");
            for (f, t) in p.fields.iter_mut().zip(&texts) {
                f.value.clone_from(t);
            }
            c.fields[0].value.clone_from(&texts[0]);
            let data = vault(vec![c, p]);
            let mut b = Filling::default();
            let (inc, rx) = ask_on(PAGE, &kinds);
            b.intake(vec![inc], &data);
            if let Some(shown) = b.front() {
                let named: Vec<Detail> = shown.cards.iter().chain(shown.people).flat_map(|o| o.gives.clone()).collect();
                prop_assert!(named.iter().all(|k| kinds.contains(k)));
                b.decide(give(Some("visa"), Some("me")), &data);
                let r = rx.try_recv().unwrap();
                let given: Vec<Detail> = r.details.iter().map(|g| g.kind).collect();
                prop_assert_eq!(given, named);
                prop_assert!(r.details.iter().all(|g| !g.text.contains("98765")));
            }
        }
    }
}
