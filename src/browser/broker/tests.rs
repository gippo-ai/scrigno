//! The broker's rules, one by one, with stand-ins for the hub's requests and for the person.

use super::*;
use std::sync::mpsc::Receiver;

const BROWSER: &str = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

fn login(title: &str, user: &str, password: &str, url: &str) -> Item {
    let mut i = Item::new(Category::Login, "v");
    i.title = title.into();
    i.username = user.into();
    i.password = password.into();
    i.urls = vec!["".into(), url.into()];
    i
}

fn data() -> VaultData {
    let mut d = VaultData::new("t");
    let mut github = login("GitHub", "anna", "pw-github", "https://github.com/login");
    github.otp = "JBSWY3DPEHPK3PXP".into();
    d.items.extend([
        github,
        login("Mail", "anna", "pw-mail", "mail.example.com"),
        login("Mail (work)", "work", "pw-work", "https://mail.example.com"),
        login("User only", "carla", "", "https://half.example.com"),
    ]);
    let mut gone = login("Old", "anna", "pw-old", "https://old.example.com");
    gone.archived = true;
    let mut card = login("Card", "anna", "pw-card", "https://card.example.com");
    card.category = Category::CreditCard;
    d.items.extend([gone, card]);
    d
}

fn peer(browser: &str, exe: Option<u8>) -> PeerInfo {
    PeerInfo {
        pid: 100,
        path: "/Applications/Scrigno.app/Contents/MacOS/scrigno".into(),
        session: 1,
        requester_path: browser.into(),
        requester_exe: exe.map(|b| [b; 32]),
        chain: vec![(99, browser.into())],
        is_scrigno: true,
    }
}

type Asked = (Incoming<Browser>, Receiver<Response>);

fn ask_as(who: PeerInfo, page: &str, want: &[Want], login: Option<&str>) -> Asked {
    let question = Question {
        page: Address::page(page).unwrap(),
        want: want.to_vec(),
        login: login.map(Into::into),
        passkey: None,
        keep: None,
        details: None,
    };
    Incoming::for_test(question, who)
}

fn ask(page: &str) -> Asked {
    ask_as(peer(BROWSER, Some(1)), page, &[Want::Username, Want::Password], None)
}

fn answer(rx: &Receiver<Response>) -> Response {
    rx.try_recv().expect("an answer was sent")
}

fn id(d: &VaultData, title: &str) -> String {
    d.items.iter().find(|i| i.title == title).unwrap().id.clone()
}

#[test]
fn the_first_time_the_person_is_asked_and_then_until_lock_it_fills_at_once() {
    let (d, mut b) = (data(), Broker::default());
    let (inc, rx) = ask("https://github.com");
    assert!(b.intake(vec![inc], &d).is_empty());
    assert!(rx.try_recv().is_err(), "nothing leaves before the person decides");
    let prompt = b.front().unwrap();
    assert_eq!(prompt.question.page.to_string(), "https://github.com");
    assert_eq!(prompt.logins.len(), 1);
    let lines = b.decide(Some(&id(&d, "GitHub")), &d);
    let r = answer(&rx);
    assert_eq!(
        (r.username.as_deref(), r.password.as_deref()),
        (Some("anna"), Some("pw-github"))
    );
    assert_eq!(r.otp, None, "the page has no field for it");
    assert_eq!(lines[0].outcome, outcome::ALLOWED);
    assert!(!format!("{lines:?}").contains("pw-github"));

    let (inc, rx) = ask("https://github.com");
    assert_eq!(b.intake(vec![inc], &d).len(), 1);
    assert_eq!(answer(&rx).password.as_deref(), Some("pw-github"));

    b.lock();
    let (inc, rx) = ask("https://github.com");
    b.intake(vec![inc], &d);
    assert!(b.is_waiting() && rx.try_recv().is_err(), "asked again after a lock");
}

#[test]
fn an_approval_is_for_one_browser_and_one_address() {
    let (d, mut b) = (data(), Broker::default());
    let (inc, _rx) = ask("https://github.com");
    b.intake(vec![inc], &d);
    b.decide(Some(&id(&d, "GitHub")), &d);
    let both = [Want::Username, Want::Password];
    for other in [
        ask_as(
            peer("/Applications/Dia.app/Contents/MacOS/Dia", Some(1)),
            "https://github.com",
            &both,
            None,
        ),
        ask_as(peer(BROWSER, Some(2)), "https://github.com", &both, None),
        ask("https://www.github.com"),
    ] {
        b.intake(vec![other.0], &d);
        assert!(b.is_waiting() && other.1.try_recv().is_err());
        b.lock();
        let (inc, _rx) = ask("https://github.com");
        b.intake(vec![inc], &d);
        b.decide(Some(&id(&d, "GitHub")), &d);
    }
}

#[test]
fn a_browser_that_cannot_be_identified_is_asked_about_every_time() {
    let (d, mut b) = (data(), Broker::default());
    for _ in 0..2 {
        let (inc, rx) = ask_as(peer("", None), "https://github.com", &[Want::Password], None);
        b.intake(vec![inc], &d);
        assert!(b.is_waiting() && rx.try_recv().is_err());
        b.decide(Some(&id(&d, "GitHub")), &d);
        assert!(answer(&rx).ok);
    }
}

#[test]
fn an_address_without_a_login_is_told_so_and_not_written_down() {
    let (d, mut b) = (data(), Broker::default());
    for page in [
        "https://example.org",
        "https://github.com.example.org",
        "http://github.com",
        "https://old.example.com",
        "https://card.example.com",
    ] {
        let (inc, rx) = ask(page);
        assert!(b.intake(vec![inc], &d).is_empty(), "{page}");
        assert_eq!(answer(&rx).code, "not_found", "{page}");
        assert!(!b.is_waiting());
    }
}

#[test]
fn with_several_logins_the_person_picks_and_cannot_be_given_another() {
    let (d, mut b) = (data(), Broker::default());
    let page = "https://mail.example.com";
    let (inc, rx) = ask(page);
    b.intake(vec![inc], &d);
    assert_eq!(b.front().unwrap().logins.len(), 2);
    b.decide(Some(&id(&d, "Mail (work)")), &d);
    assert_eq!(answer(&rx).password.as_deref(), Some("pw-work"));

    // approved now: the extension is given the names to choose from, and no secret
    let (inc, rx) = ask(page);
    let lines = b.intake(vec![inc], &d);
    assert_eq!(
        lines[0].key, "Mail, Mail (work)",
        "names were given: that is written down too"
    );
    let r = answer(&rx);
    assert_eq!(
        r.logins.iter().map(|l| l.title.as_str()).collect::<Vec<_>>(),
        ["Mail", "Mail (work)"]
    );
    assert_eq!((&r.username, &r.password, &r.otp), (&None, &None, &None));

    let pick = |title| ask_as(peer(BROWSER, Some(1)), page, &[Want::Password], Some(&id(&d, title)));
    let (inc, rx) = pick("Mail");
    b.intake(vec![inc], &d);
    assert_eq!(answer(&rx).password.as_deref(), Some("pw-mail"));
    // a login of another site cannot be had by naming it
    let (inc, rx) = pick("GitHub");
    b.intake(vec![inc], &d);
    let r = answer(&rx);
    assert_eq!((r.code.as_str(), &r.password), ("not_found", &None));
}

#[test]
fn only_what_the_page_has_a_field_for_is_given() {
    let (d, mut b) = (data(), Broker::default());
    let who = || peer(BROWSER, Some(1));
    let (inc, rx) = ask_as(who(), "https://github.com", &[Want::Otp], None);
    b.intake(vec![inc], &d);
    b.decide(Some(&id(&d, "GitHub")), &d);
    let r = answer(&rx);
    assert_eq!(r.otp.as_ref().map(String::len), Some(6), "the code, not the seed");
    assert_eq!((&r.username, &r.password), (&None, &None));
    // a login without a password is not one for a page that asks for just that
    let half = "https://half.example.com";
    let (inc, rx) = ask_as(who(), half, &[Want::Password], None);
    b.intake(vec![inc], &d);
    assert_eq!(answer(&rx).code, "not_found");
    let (inc, _rx) = ask_as(who(), half, &[Want::Username, Want::Password], None);
    b.intake(vec![inc], &d);
    assert!(b.is_waiting());
}

#[test]
fn a_refusal_lasts_and_hanging_up_counts_as_one() {
    let (d, mut b) = (data(), Broker::default());
    let (inc, rx) = ask("https://github.com");
    b.intake(vec![inc], &d);
    assert_eq!(b.decide(None, &d)[0].outcome, outcome::REFUSED);
    assert_eq!(answer(&rx).code, "denied");
    let mut logged = 0;
    for _ in 0..5 {
        let (inc, rx) = ask("https://github.com");
        logged += b.intake(vec![inc], &d).len();
        assert_eq!(answer(&rx).code, "denied", "without asking again");
        assert!(!b.is_waiting());
    }
    assert_eq!(logged, 1, "written down, but not over and over");

    let (inc, _rx) = ask("https://mail.example.com");
    let gone = inc.gone_flag();
    b.intake(vec![inc], &d);
    gone.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(b.expire()[0].outcome, outcome::UNANSWERED);
    assert!(b.front().is_none(), "the window goes away");
    let (inc, rx) = ask("https://mail.example.com");
    b.intake(vec![inc], &d);
    assert_eq!(answer(&rx).code, "denied");
}

#[test]
fn another_program_on_the_endpoint_is_refused_and_cannot_flood_the_log() {
    let (d, mut b) = (data(), Broker::default());
    let mut logged = 0;
    for _ in 0..5 {
        let mut who = peer(BROWSER, Some(1));
        who.is_scrigno = false;
        let (inc, rx) = ask_as(who, "https://github.com", &[Want::Password], None);
        let lines = b.intake(vec![inc], &d);
        assert!(
            !format!("{lines:?}").contains("github.com"),
            "it may be an address without a login"
        );
        logged += lines.len();
        assert_eq!(answer(&rx).code, "stranger");
        assert!(!b.is_waiting());
    }
    assert_eq!(logged, 1);
}

#[test]
fn no_more_than_a_few_wait_and_a_lock_answers_them_all() {
    let (d, mut b) = (data(), Broker::default());
    let asked: Vec<_> = (0..MAX_WAITING + 1).map(|_| ask("https://github.com")).collect();
    let (requests, answers): (Vec<_>, Vec<_>) = asked.into_iter().unzip();
    b.intake(requests, &d);
    assert_eq!(answer(&answers[MAX_WAITING]).code, "busy");
    b.lock();
    for rx in &answers[..MAX_WAITING] {
        assert_eq!(answer(rx).code, "locked");
    }
    assert!(!b.is_waiting());
}

#[test]
fn a_login_deleted_while_the_person_decides_gives_nothing_and_is_written_down() {
    let (mut d, mut b) = (data(), Broker::default());
    let (inc, rx) = ask("https://github.com");
    b.intake(vec![inc], &d);
    let github = id(&d, "GitHub");
    d.items.retain(|i| i.id != github);
    let lines = b.decide(Some(&github), &d);
    assert_eq!(answer(&rx).code, "not_found");
    assert_eq!(lines[0].outcome, outcome::UNANSWERED);
}

#[test]
fn the_longest_list_of_names_fits_in_one_message() {
    let (mut d, mut b) = (data(), Broker::default());
    let long = "\u{1F511}".repeat(500);
    for _ in 0..80 {
        d.items.push(login(&long, &long, "pw", "https://many.example.com"));
    }
    let page = "https://many.example.com";
    let (inc, _rx) = ask(page);
    b.intake(vec![inc], &d);
    b.decide(Some(&d.items.last().unwrap().id), &d);
    let (inc, rx) = ask(page);
    b.intake(vec![inc], &d);
    let r = answer(&rx);
    assert!(!r.logins.is_empty());
    assert!(serde_json::to_vec(&r).unwrap().len() <= crate::hub::wire::MAX_MESSAGE);
}
