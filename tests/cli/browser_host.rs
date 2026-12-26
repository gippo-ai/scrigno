//! The local program that a browser starts for the extension: the real binary, spoken to the way a browser does.

use super::{FakeApp, failure};
use std::io::Write;
use std::process::{Command, Output, Stdio};

const EXTENSION: &str = "chrome-extension://bniabpbioogmlgnmjonagkciohcbigeg/";

/// Start the program as a browser would and send it one message. The input stays open until the program has ended, unless
/// the message is cut short: closing it is how a browser says that nobody waits any more.
fn host(app: &FakeApp, caller: &str, message: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .arg(caller)
        .env("SCRIGNO_HOME", &app.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    // a program that refuses its caller may be gone already
    let _ = input.write_all(message);
    let whole = message.len() > 4 && message.len() == 4 + u32::from_ne_bytes(message[..4].try_into().unwrap()) as usize;
    let open = whole.then_some(input);
    let out = child.wait_with_output().unwrap();
    drop(open);
    out
}

/// A message with its length in front, in the byte order of the machine.
fn framed(text: &str) -> Vec<u8> {
    [&(text.len() as u32).to_ne_bytes()[..], text.as_bytes()].concat()
}

fn reply(out: &Output) -> serde_json::Value {
    let (len, body) = out.stdout.split_at(4);
    assert_eq!(u32::from_ne_bytes(len.try_into().unwrap()) as usize, body.len());
    serde_json::from_slice(body).unwrap()
}

#[test]
fn an_answer_of_the_app_goes_back_to_the_browser() {
    let app = FakeApp::start_on("browser", "host-answer", |_| {
        r#"{"ok":true,"username":"ada","password":"s3cret"}"#.into()
    });
    let ask = r#"{"v":1,"origin":"https://github.com","want":["username","password"]}"#;
    let out = host(&app, EXTENSION, &framed(ask));
    let got = reply(&out);
    assert_eq!((&got["username"], &got["password"]), (&"ada".into(), &"s3cret".into()));
    let seen = app.requests.lock().unwrap();
    assert_eq!(seen.len(), 1);
    let sent: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    assert_eq!(sent["origin"], "https://github.com");
}

#[test]
fn a_refusal_carries_its_code_and_no_secret() {
    let app = FakeApp::start_on("browser", "host-refusal", |_| failure("denied", "No."));
    let ask = r#"{"v":1,"origin":"https://github.com","want":["password"]}"#;
    let got = reply(&host(&app, EXTENSION, &framed(ask)));
    assert_eq!((&got["ok"], &got["code"]), (&false.into(), &"denied".into()));
    assert!(got.get("password").is_none_or(|p| p.is_null()));
}

#[test]
fn another_extension_and_a_broken_message_never_reach_the_app() {
    let app = FakeApp::start_on("browser", "host-stranger", |_| {
        r#"{"ok":true,"password":"s3cret"}"#.into()
    });
    let ask = framed(r#"{"v":1,"origin":"https://github.com","want":["password"]}"#);
    let other = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/";
    for (caller, message) in [
        (other, &ask[..]),
        (EXTENSION, &framed("not json")[..]),
        (EXTENSION, &u32::MAX.to_ne_bytes()[..]),
        (EXTENSION, &ask[..10]),
    ] {
        let out = host(&app, caller, message);
        assert!(!String::from_utf8_lossy(&out.stdout).contains("s3cret"));
    }
    assert!(app.requests.lock().unwrap().is_empty());
}
