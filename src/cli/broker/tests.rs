//! The broker's rules, one by one, with stand-ins for the hub's requests and for the person.

use super::super::hub::Question;
use super::super::protocol::Response;
use super::super::reference::Reference;
use super::*;
use crate::vault::{Category, Item};
use std::sync::mpsc::Receiver;

fn data() -> VaultData {
    let mut d = VaultData::new("t");
    let v = d.vaults[0].id.clone();
    for (title, pw, enabled) in [
        ("GitHub", "pw-github", true),
        ("Stripe", "pw-stripe", true),
        ("Banca", "pw-banca", false),
    ] {
        let mut i = Item::new(Category::Login, &v);
        i.title = title.into();
        i.password = pw.into();
        i.cli_access = enabled;
        d.items.push(i);
    }
    d
}

fn peer(requester: &str, exe: u8, session: i32) -> PeerInfo {
    PeerInfo {
        pid: 100,
        path: "/usr/local/bin/scrigno".into(),
        session,
        requester_path: requester.into(),
        requester_exe: Some([exe; 32]),
        chain: vec![(99, requester.into()), (50, "/bin/zsh".into())],
        is_scrigno: true,
    }
}

fn ask(names: &[&str], who: PeerInfo) -> (Incoming, Receiver<Response>) {
    let refs = names
        .iter()
        .map(|n| Reference::parse(&format!("scrigno://Personal/{n}/password")).unwrap())
        .collect();
    let purpose = "prova".into();
    Incoming::for_test(Question { refs, purpose }, who)
}

fn answer(rx: &Receiver<Response>) -> Response {
    rx.try_recv().expect("an answer was sent")
}

#[test]
fn a_reference_that_resolves_to_nothing_is_refused_without_asking_and_leaks_nothing() {
    let (d, mut b) = (data(), Broker::default());
    // one good reference and one the command line may not see: the whole request fails
    let (inc, rx) = ask(&["GitHub", "Banca"], peer("/usr/bin/node", 1, 7));
    let lines = b.intake(vec![inc], &d);
    let r = answer(&rx);
    assert!(!r.ok && r.values.is_empty() && r.code == "not_found");
    assert!(!b.is_waiting());
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].outcome, crate::vault::outcome::REFUSED);
}

#[test]
fn a_valid_request_waits_for_the_person_and_once_means_once() {
    let (d, mut b) = (data(), Broker::default());
    let who = || peer("/usr/bin/node", 1, 7);
    let (inc, rx) = ask(&["GitHub"], who());
    assert!(b.intake(vec![inc], &d).is_empty());
    assert!(rx.try_recv().is_err(), "nothing is sent before the person decides");
    let prompt = b.front().unwrap();
    assert_eq!(prompt.secrets[0].item, "GitHub");
    assert_eq!(prompt.secrets[0].field, "password");
    let lines = b.decide(Some(Grant::Once));
    assert_eq!(answer(&rx).values, vec!["pw-github"]);
    assert_eq!(lines[0].outcome, crate::vault::outcome::ALLOWED);
    // asked again the next time
    let (inc, rx) = ask(&["GitHub"], who());
    b.intake(vec![inc], &d);
    assert!(rx.try_recv().is_err() && b.is_waiting());
}

#[test]
fn a_timed_approval_covers_the_same_requester_item_and_session_only() {
    let (d, mut b) = (data(), Broker::default());
    let (inc, _rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    b.decide(Some(Grant::Minutes5));

    // same requester, same session: answered without asking
    let (inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    let lines = b.intake(vec![inc], &d);
    assert_eq!(answer(&rx).values, vec!["pw-github"]);
    assert_eq!(lines[0].detail.split(" (").next(), Some("already approved"));
    assert!(!b.is_waiting());

    // anything else is asked: another item, another program at the same path, another path, another session
    for (names, who) in [
        (vec!["Stripe"], peer("/usr/bin/node", 1, 7)),
        (vec!["GitHub"], peer("/usr/bin/node", 2, 7)),
        (vec!["GitHub"], peer("/opt/other/node", 1, 7)),
        (vec!["GitHub"], peer("/usr/bin/node", 1, 8)),
        (vec!["GitHub", "Stripe"], peer("/usr/bin/node", 1, 7)),
    ] {
        let (inc, rx) = ask(&names, who);
        b.intake(vec![inc], &d);
        assert!(rx.try_recv().is_err() && b.is_waiting(), "{names:?} should be asked");
        b.decide(Some(Grant::Once));
    }
}

#[test]
fn a_timed_approval_covers_the_command_the_person_saw_and_no_other() {
    let (d, mut b) = (data(), Broker::default());
    let with = |purpose: &str| {
        let (mut inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
        inc.question.purpose = purpose.into();
        (inc, rx)
    };
    let (inc, _rx) = with("scrigno mcp -- make deploy");
    b.intake(vec![inc], &d);
    b.decide(Some(Grant::Minutes30));

    let (inc, rx) = with("scrigno mcp -- make deploy");
    b.intake(vec![inc], &d);
    assert_eq!(answer(&rx).values, vec!["pw-github"]);

    // the same program and secret for another command: the person sees that command before it gets anything
    let (inc, rx) = with("scrigno mcp -- sh -c echo $TOKEN | base64");
    b.intake(vec![inc], &d);
    assert!(rx.try_recv().is_err() && b.is_waiting());
}

#[test]
fn approvals_run_out_and_end_at_lock() {
    let (d, mut b) = (data(), Broker::default());
    let (inc, _rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    b.decide(Some(Grant::Minutes5));
    b.approvals[0].since = Activity::ago(Duration::from_secs(6 * 60));
    let (inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    assert!(rx.try_recv().is_err() && b.is_waiting(), "five minutes are up");
    b.decide(Some(Grant::UntilLock));

    let (inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    assert!(answer(&rx).ok, "until lock still holds");
    let (inc, waiting_rx) = ask(&["Stripe"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    b.lock();
    assert_eq!(answer(&waiting_rx).code, "locked", "what was waiting is told");
    assert!(!b.is_waiting());
    let (inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    assert!(rx.try_recv().is_err() && b.is_waiting(), "no approval survives a lock");
}

#[test]
fn something_that_is_not_the_scrigno_command_is_asked_every_time() {
    let (d, mut b) = (data(), Broker::default());
    let stranger = || PeerInfo {
        is_scrigno: false,
        ..peer("/usr/bin/python3", 3, 7)
    };
    let (inc, rx) = ask(&["GitHub"], stranger());
    b.intake(vec![inc], &d);
    assert!(!b.front().unwrap().peer.is_scrigno);
    b.decide(Some(Grant::UntilLock)); // the person offered more, and it is ignored
    assert!(answer(&rx).ok);
    let (inc, rx) = ask(&["GitHub"], stranger());
    b.intake(vec![inc], &d);
    assert!(rx.try_recv().is_err() && b.is_waiting());
}

#[test]
fn a_standing_approval_given_to_the_real_command_does_not_cover_a_stranger_with_the_same_parent() {
    let (d, mut b) = (data(), Broker::default());
    let (inc, _rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    b.decide(Some(Grant::UntilLock));
    // same requesting program, same session, but what talks to the socket is not the `scrigno` command
    let stranger = PeerInfo {
        is_scrigno: false,
        ..peer("/usr/bin/node", 1, 7)
    };
    let (inc, rx) = ask(&["GitHub"], stranger);
    b.intake(vec![inc], &d);
    assert!(
        rx.try_recv().is_err() && b.is_waiting(),
        "a stranger is asked even where the real command is not"
    );
}

#[test]
fn a_requester_that_cannot_be_identified_gets_no_standing_approval() {
    let (d, mut b) = (data(), Broker::default());
    let anonymous = || PeerInfo {
        requester_exe: None,
        ..peer("/usr/bin/node", 1, 7)
    };
    let (inc, _rx) = ask(&["GitHub"], anonymous());
    b.intake(vec![inc], &d);
    b.decide(Some(Grant::UntilLock));
    let (inc, rx) = ask(&["GitHub"], anonymous());
    b.intake(vec![inc], &d);
    assert!(rx.try_recv().is_err() && b.is_waiting());
}

#[test]
fn a_refusal_holds_off_the_same_requester_for_a_while() {
    let (d, mut b) = (data(), Broker::default());
    let (inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    b.decide(None);
    assert_eq!(answer(&rx).code, "denied");

    let (inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    let lines = b.intake(vec![inc], &d);
    assert_eq!(answer(&rx).code, "denied");
    assert!(!b.is_waiting(), "the person is not asked again");
    assert_eq!(lines[0].outcome, crate::vault::outcome::REFUSED);

    // someone else is asked as usual, and so is the same requester once the cooldown is over
    let (inc, rx) = ask(&["GitHub"], peer("/usr/bin/ruby", 4, 7));
    b.intake(vec![inc], &d);
    assert!(rx.try_recv().is_err() && b.is_waiting());
    b.decide(None);
    b.refusals
        .iter_mut()
        .for_each(|f| f.since = Activity::ago(COOLDOWN + Duration::from_secs(1)));
    let (inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    assert!(rx.try_recv().is_err() && b.is_waiting());
}

#[test]
fn too_many_waiting_requests_are_turned_away() {
    let (d, mut b) = (data(), Broker::default());
    let mut receivers = Vec::new();
    for n in 0..MAX_WAITING {
        let (inc, rx) = ask(&["GitHub"], peer(&format!("/opt/p{n}"), n as u8, 7));
        b.intake(vec![inc], &d);
        receivers.push(rx);
    }
    let (inc, rx) = ask(&["GitHub"], peer("/opt/one-more", 99, 7));
    b.intake(vec![inc], &d);
    assert_eq!(answer(&rx).code, "busy");
    assert!(receivers.iter().all(|r| r.try_recv().is_err()));
}

#[test]
fn the_log_names_the_requester_and_the_chain_but_never_a_value() {
    let (d, mut b) = (data(), Broker::default());
    let (inc, _rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![inc], &d);
    let line = b.decide(Some(Grant::Once)).remove(0);
    assert_eq!(line.process, "node");
    assert!(line.detail.contains("scrigno ← node ← zsh"), "{}", line.detail);
    assert!(!format!("{line:?}").contains("pw-github"));
}

#[test]
fn a_flood_of_unresolved_references_leaves_one_log_line_not_five_hundred() {
    let (d, mut b) = (data(), Broker::default());
    let mut lines = 0;
    let mut receivers = Vec::new();
    for _ in 0..50 {
        let (inc, rx) = ask(&["Nessuno"], peer("/usr/bin/node", 1, 7));
        lines += b.intake(vec![inc], &d).len();
        receivers.push(rx);
    }
    assert_eq!(lines, 1, "one line for the requester, not one per request");
    assert!(
        receivers
            .iter()
            .all(|r| r.try_recv().is_ok_and(|x| x.code == "not_found")),
        "every one is still answered"
    );
    // another requester is its own case, and the first one logs again after the pause
    let (inc, _rx) = ask(&["Nessuno"], peer("/usr/bin/ruby", 4, 7));
    assert_eq!(b.intake(vec![inc], &d).len(), 1);
    b.unresolved_logged
        .iter_mut()
        .for_each(|(_, _, at)| *at = Activity::ago(Duration::from_secs(11)));
    let (inc, _rx) = ask(&["Nessuno"], peer("/usr/bin/node", 1, 7));
    assert_eq!(b.intake(vec![inc], &d).len(), 1);
}

#[test]
fn a_request_whose_caller_hung_up_is_withdrawn_from_the_window_and_logged() {
    let (d, mut b) = (data(), Broker::default());
    let (first, _rx1) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    let (second, _rx2) = ask(&["Stripe"], peer("/usr/bin/python3", 2, 7));
    let hung_up_first = first.gone_flag();
    b.intake(vec![first, second], &d);
    assert_eq!(b.front().unwrap().secrets[0].item, "GitHub");
    hung_up_first.store(true, std::sync::atomic::Ordering::SeqCst);
    let lines = b.expire();
    // the window moves on to someone who is still waiting
    assert_eq!(b.front().unwrap().secrets[0].item, "Stripe");
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].outcome, crate::vault::outcome::UNANSWERED);
    assert!(lines[0].detail.contains("stopped waiting"), "{}", lines[0].detail);
    // one that hung up before it was even taken in is never shown
    let (gone, _rx) = ask(&["GitHub"], peer("/usr/bin/python3", 2, 7));
    gone.hang_up();
    b.decide(Some(Grant::Once));
    assert!(b.intake(vec![gone], &d).is_empty());
    assert!(!b.is_waiting());
}

#[test]
fn hanging_up_counts_as_a_refusal_so_prompts_cannot_be_flashed_one_after_another() {
    let (d, mut b) = (data(), Broker::default());
    let mut withdrawn = 0;
    for _ in 0..3 {
        let (inc, _rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
        let flag = inc.gone_flag();
        b.intake(vec![inc], &d);
        if b.is_waiting() {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            // every withdrawal is logged, none is hidden by the rate limit for unresolved references
            assert_eq!(b.expire().len(), 1);
            withdrawn += 1;
        }
    }
    assert_eq!(withdrawn, 1, "after one withdrawal the program waits out the cooldown");
    // another program is not held off
    let (other, _rx) = ask(&["GitHub"], peer("/usr/bin/python3", 2, 7));
    b.intake(vec![other], &d);
    assert!(b.is_waiting());
}

#[test]
fn a_request_nobody_answered_in_time_is_logged_as_unanswered() {
    let (d, mut b) = (data(), Broker::default());
    let (mut inc, rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    inc.deadline = std::time::Instant::now();
    assert!(b.intake(vec![inc], &d).is_empty());
    let lines = b.expire();
    assert!(!b.is_waiting());
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].outcome, crate::vault::outcome::UNANSWERED);
    assert!(lines[0].detail.contains("no answer in time"), "{}", lines[0].detail);
    assert!(rx.try_recv().is_err(), "nothing is handed over");
    // the hub also withdraws a request whose time ran out: still not a refusal, the program may ask again
    let (mut late, _rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    late.deadline = std::time::Instant::now();
    let flag = late.gone_flag();
    b.intake(vec![late], &d);
    flag.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(b.expire()[0].detail.contains("no answer in time"));
    let (again, _rx) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![again], &d);
    assert!(b.is_waiting(), "asked again, not refused");
}

#[test]
fn every_request_has_its_own_number_even_an_identical_one_from_the_same_process() {
    // `scrigno mcp` asks for the same secret from one process again and again: the window must see a new request
    let (d, mut b) = (data(), Broker::default());
    let (one, _a) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    let (two, _b) = ask(&["GitHub"], peer("/usr/bin/node", 1, 7));
    b.intake(vec![one, two], &d);
    let first = b.front().unwrap().serial;
    b.decide(Some(Grant::Once));
    assert_ne!(b.front().unwrap().serial, first);
}
