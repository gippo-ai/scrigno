//! What the app can tell about the program that asks (Linux). It tells the real command from another program by reading
//! the image the asking process runs. A process closed to others from its start would hide that, and the app would warn
//! about its own command and remember no approval.

use super::{FakeApp, values};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use std::time::Instant;

/// What anyone else of the same user is told about the program `pid` runs: what the app relies on.
fn seen_program(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// Root sees every process, so there would be nothing to test.
fn is_root() -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").unwrap().uid() == 0
}

fn becomes_hidden(pid: u32) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if seen_program(pid).is_none() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// An app that says when it was asked, and answers only when told to.
fn slow_app(name: &str) -> (FakeApp, Receiver<()>, Sender<()>) {
    let ((asked, was_asked), (go, wait)) = (channel(), channel::<()>());
    let app = FakeApp::start(name, move |_| {
        asked.send(()).unwrap();
        wait.recv().unwrap();
        values(&["s3cret"])
    });
    (app, was_asked, go)
}

#[test]
fn the_app_can_identify_the_command_while_it_asks() {
    if is_root() {
        eprintln!("skipped: root can identify every process");
        return;
    }
    let (app, was_asked, go) = slow_app("who");
    let mut child = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .args(["read", "scrigno://Personal/GitHub/password"])
        .env("SCRIGNO_HOME", &app.dir)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    was_asked.recv_timeout(Duration::from_secs(10)).unwrap();
    let seen = seen_program(child.id());
    go.send(()).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(
        seen.as_deref(),
        Some(std::path::Path::new(env!("CARGO_BIN_EXE_scrigno")))
    );
}

/// The browser's local program: the app refuses to answer anything it cannot tell is `scrigno`.
#[test]
fn the_app_can_identify_the_program_a_browser_starts() {
    if is_root() {
        eprintln!("skipped: root can identify every process");
        return;
    }
    let ((asked, was_asked), (go, wait)) = (channel(), channel::<()>());
    let app = FakeApp::start_on("browser", "who-browser", move |_| {
        asked.send(()).unwrap();
        wait.recv().unwrap();
        r#"{"ok":true,"password":"s3cret"}"#.into()
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .arg("chrome-extension://bniabpbioogmlgnmjonagkciohcbigeg/")
        .env("SCRIGNO_HOME", &app.dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let body = br#"{"v":1,"origin":"https://github.com","want":["password"]}"#;
    stdin.write_all(&(body.len() as u32).to_ne_bytes()).unwrap();
    stdin.write_all(body).unwrap();
    was_asked.recv_timeout(Duration::from_secs(10)).unwrap();
    let seen = seen_program(child.id());
    go.send(()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("s3cret"));
    assert_eq!(
        seen.as_deref(),
        Some(std::path::Path::new(env!("CARGO_BIN_EXE_scrigno")))
    );
    drop(stdin);
}

#[test]
fn the_agent_server_is_identified_at_every_request_and_closed_while_it_holds_a_secret() {
    if is_root() {
        eprintln!("skipped: root can identify every process");
        return;
    }
    let (app, was_asked, go) = slow_app("who-mcp");
    let mut child = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .arg("mcp")
        .env("SCRIGNO_HOME", &app.dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
    writeln!(
        stdin,
        "{}",
        serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}})
    )
    .unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(&mut reader, &mut line).unwrap();
    for id in 1..=2 {
        let call = serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": "scrigno_run",
            "arguments": {"command": ["sleep", "1"], "env": {"TOKEN": "scrigno://Personal/GitHub/password"}}}});
        writeln!(stdin, "{call}").unwrap();
        was_asked.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(
            seen_program(child.id()).as_deref(),
            Some(std::path::Path::new(env!("CARGO_BIN_EXE_scrigno"))),
            "request {id}"
        );
        go.send(()).unwrap();
        assert!(
            becomes_hidden(child.id()),
            "closed once it has the answer to request {id}"
        );
        line.clear();
        std::io::BufRead::read_line(&mut reader, &mut line).unwrap();
        assert!(line.contains("\"isError\":false"), "{line}");
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

/// `scrigno mcp` lives on after a request that got no answer, perhaps while another call still holds a secret.
#[test]
fn the_agent_server_is_closed_again_after_a_request_that_failed() {
    if is_root() {
        eprintln!("skipped: root can identify every process");
        return;
    }
    let (app, was_asked, go) = slow_app("who-mcp-failed");
    let mut child = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .arg("mcp")
        .env("SCRIGNO_HOME", &app.dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for message in [
        serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "scrigno_run",
            "arguments": {"command": ["true"], "env": {"TOKEN": "scrigno://Personal/GitHub/password"}}}}),
    ] {
        writeln!(stdin, "{message}").unwrap();
    }
    was_asked.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(seen_program(child.id()).is_some(), "open while it asks");
    let cancel = serde_json::json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 1}});
    writeln!(stdin, "{cancel}").unwrap();
    let hidden = becomes_hidden(child.id());
    let _ = go.send(());
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert!(hidden, "closed once the request was given up");
}
