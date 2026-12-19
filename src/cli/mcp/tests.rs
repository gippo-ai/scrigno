//! The MCP server against a stand-in app: the protocol, the checks on what an agent sends, and above all that a
//! secret used by a command never comes back to the agent.

use super::run::{KEEP, MARK, conceal};
use super::*;
use serde_json::Map;
use std::sync::{Arc, Mutex};

const SECRET: &str = "hunter2-very-secret";
const TOKEN: &str = "scrigno://Personal/GitHub/password";

/// The references and the stated purpose of each read the app was asked for.
type Asked = Vec<(Vec<String>, String)>;

/// The app: answers every read with `SECRET` (or refuses), and remembers what it was asked.
#[derive(Clone, Default)]
struct Fake {
    refuse: bool,
    asked: Arc<Mutex<Asked>>,
}

impl Backend for Fake {
    fn unlocked(&self) -> Result<bool, Failure> {
        Ok(!self.refuse)
    }

    fn read(&self, refs: &[String], purpose: &str, _: &AtomicBool) -> Result<Vec<Zeroizing<String>>, Failure> {
        self.asked.lock().unwrap().push((refs.to_vec(), purpose.to_string()));
        if self.refuse {
            return Err(Failure {
                status: 4,
                message: "the person said no".into(),
            });
        }
        Ok(refs.iter().map(|_| Zeroizing::new(SECRET.to_string())).collect())
    }
}

fn ask(server: &Server<Fake>, msg: Value) -> Value {
    server.respond(&msg.to_string()).expect("an answer")
}

fn call(server: &Server<Fake>, name: &str, args: Value) -> Value {
    let msg = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": name, "arguments": args}});
    let reply = ask(server, msg);
    assert_eq!(reply["id"], 7);
    reply["result"].clone()
}

fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

/// A command for this platform's shell.
fn shell(unix: &str, windows: &str) -> Value {
    if cfg!(windows) {
        json!(["cmd", "/C", windows])
    } else {
        json!(["sh", "-c", unix])
    }
}

#[test]
fn initialize_agrees_on_a_version_it_knows() {
    let server = Server::new(Fake::default());
    for (asked, agreed) in [
        ("2025-06-18", "2025-06-18"),
        ("2024-11-05", "2024-11-05"),
        ("1999-01-01", PROTOCOL_VERSIONS[0]),
    ] {
        let reply = ask(
            &server,
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": asked}}),
        );
        assert_eq!(reply["result"]["protocolVersion"], agreed);
        assert_eq!(reply["result"]["serverInfo"]["name"], "scrigno");
        assert!(reply["result"]["capabilities"]["tools"].is_object());
    }
}

#[test]
fn there_is_no_tool_that_returns_a_secret() {
    let server = Server::new(Fake::default());
    let reply = ask(&server, json!({"jsonrpc": "2.0", "id": "a", "method": "tools/list"}));
    let names: Vec<&str> = reply["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["scrigno_status", "scrigno_run"]);
    let reply = ask(
        &server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "scrigno_read", "arguments": {}}}),
    );
    assert_eq!(reply["error"]["code"], -32602);
}

#[test]
fn malformed_messages_get_json_rpc_errors_and_notifications_get_nothing() {
    let server = Server::new(Fake::default());
    let code = |line: &str| server.respond(line).map(|r| r["error"]["code"].as_i64().unwrap());
    assert_eq!(code("{not json"), Some(-32700));
    assert_eq!(code("[1, 2]"), Some(-32600));
    assert_eq!(code(r#"{"id": 1, "method": "ping"}"#), Some(-32600));
    assert_eq!(
        code(r#"{"jsonrpc": "2.0", "id": null, "method": "ping"}"#),
        Some(-32600)
    );
    assert_eq!(
        code(r#"{"jsonrpc": "2.0", "id": 3, "method": "resources/list"}"#),
        Some(-32601)
    );
    assert_eq!(
        code(r#"{"jsonrpc": "2.0", "method": "notifications/initialized"}"#),
        None
    );
    assert_eq!(code(r#"{"jsonrpc": "2.0", "id": 4, "result": {}}"#), None);
    let pong = server
        .respond(r#"{"jsonrpc": "2.0", "id": 5, "method": "ping"}"#)
        .unwrap();
    assert_eq!(pong["result"], json!({}));
}

#[test]
fn a_secret_used_by_the_command_comes_back_concealed() {
    let fake = Fake::default();
    let server = Server::new(fake.clone());
    let command = shell(
        "printf 'token=%s\\n' \"$TOKEN\"; printf 'err=%s' \"$TOKEN\" >&2",
        "echo token=%TOKEN% & echo err=%TOKEN% 1>&2",
    );
    let result = call(
        &server,
        "scrigno_run",
        json!({"command": command, "env": {"TOKEN": TOKEN}}),
    );
    let out = text(&result);
    assert!(!out.contains(SECRET), "the secret leaked: {out}");
    assert!(out.contains(&format!("token={MARK}")), "{out}");
    assert!(out.contains(&format!("err={MARK}")), "{out}");
    assert!(out.contains("concealed in the output: 2"), "{out}");
    assert!(out.starts_with("exit status: 0"), "{out}");
    assert_eq!(result["isError"], false);

    let asked = fake.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, [TOKEN]);
    assert!(asked[0].1.starts_with("scrigno mcp -- "), "{}", asked[0].1);
}

#[test]
fn a_refused_request_starts_nothing() {
    let fake = Fake {
        refuse: true,
        ..Fake::default()
    };
    let server = Server::new(fake.clone());
    // a program that does not exist: had it been started, the answer would say it cannot be
    let result = call(
        &server,
        "scrigno_run",
        json!({"command": ["scrigno-no-such-program"], "env": {"TOKEN": TOKEN}}),
    );
    assert_eq!(result["isError"], true);
    assert_eq!(text(&result), "the person said no");
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
}

#[test]
fn wrong_arguments_are_explained_and_nothing_is_asked() {
    let fake = Fake::default();
    let server = Server::new(fake.clone());
    for args in [
        json!("not an object"),
        json!({"env": {"TOKEN": TOKEN}}),
        json!({"command": [], "env": {"TOKEN": TOKEN}}),
        json!({"command": [""], "env": {"TOKEN": TOKEN}}),
        json!({"command": ["true", 3], "env": {"TOKEN": TOKEN}}),
        json!({"command": ["true"]}),
        json!({"command": ["true"], "env": {}}),
        json!({"command": ["true"], "env": {"1BAD": TOKEN}}),
        json!({"command": ["true"], "env": {"TOKEN": "plain value"}}),
        json!({"command": ["true"], "env": {"TOKEN": 12}}),
        json!({"command": ["true"], "env": {"TOKEN": TOKEN}, "timeout_seconds": 0}),
        json!({"command": ["true"], "env": {"TOKEN": TOKEN}, "timeout_seconds": 601}),
        json!({"command": ["true"], "env": {"TOKEN": TOKEN}, "cwd": 5}),
        json!({"command": ["true"], "env": {"TOKEN": TOKEN}, "shell": true}),
    ] {
        let result = call(&server, "scrigno_run", args.clone());
        assert_eq!(result["isError"], true, "{args}");
        assert!(!text(&result).is_empty());
    }
    let too_many: Map<String, Value> = (0..=crate::cli::protocol::MAX_REFS)
        .map(|i| (format!("V{i}"), json!(TOKEN)))
        .collect();
    let result = call(&server, "scrigno_run", json!({"command": ["true"], "env": too_many}));
    assert_eq!(result["isError"], true);
    assert!(fake.asked.lock().unwrap().is_empty());
}

#[test]
fn a_failing_command_is_an_error_with_its_status() {
    let server = Server::new(Fake::default());
    let result = call(
        &server,
        "scrigno_run",
        json!({"command": shell("exit 3", "exit /b 3"), "env": {"TOKEN": TOKEN}}),
    );
    assert_eq!(result["isError"], true);
    assert!(text(&result).starts_with("exit status: 3"), "{}", text(&result));
}

#[test]
fn a_command_that_runs_too_long_is_stopped() {
    let server = Server::new(Fake::default());
    let started = std::time::Instant::now();
    let result = call(
        &server,
        "scrigno_run",
        json!({
            "command": shell("exec sleep 30", "ping -n 30 127.0.0.1 >NUL"),
            "env": {"TOKEN": TOKEN},
            "timeout_seconds": 1,
        }),
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(15));
    assert_eq!(result["isError"], true);
    assert!(text(&result).starts_with("stopped after 1 s"), "{}", text(&result));
}

#[test]
fn status_says_whether_scrigno_is_unlocked() {
    let open = Server::new(Fake::default());
    assert_eq!(text(&call(&open, "scrigno_status", json!({}))), "Scrigno is unlocked.");
    let locked = Server::new(Fake {
        refuse: true,
        ..Fake::default()
    });
    assert!(text(&call(&locked, "scrigno_status", json!({}))).starts_with("Scrigno is locked"));
}

#[test]
fn conceal_replaces_the_longest_secret_first_and_counts() {
    let secrets: [&[u8]; 2] = [b"abcdef", b"abc"];
    let (out, n, cut) = conceal(b"x abcdef y abc z", &secrets, KEEP);
    assert_eq!(out, format!("x {MARK} y {MARK} z"));
    assert_eq!((n, cut), (2, false));
    assert_eq!(conceal(b"", &secrets, KEEP), (String::new(), 0, false));
}

#[test]
fn no_part_of_a_secret_shows_at_the_cut() {
    let secret = b"0123456789";
    let mut data = vec![b'x'; 20];
    data.extend_from_slice(secret);
    data.extend_from_slice(b"tail");
    // the cut falls in the middle of the secret: it is replaced whole, and the rest is left out
    let (out, n, cut) = conceal(&data, &[secret], 25);
    assert_eq!(out, format!("{}{MARK}", "x".repeat(20)));
    assert_eq!((n, cut), (1, true));
}

#[test]
fn lines_are_bounded_and_endings_dropped() {
    let mut long = vec![b'a'; MAX_LINE + 10];
    long.extend_from_slice(b"\r\n{\"x\":1}\r\nlast");
    let mut input = &long[..];
    assert!(matches!(next_line(&mut input).unwrap(), Some(Line::TooLong)));
    assert!(matches!(next_line(&mut input).unwrap(), Some(Line::Text(l)) if l == b"{\"x\":1}"));
    assert!(matches!(next_line(&mut input).unwrap(), Some(Line::Text(l)) if l == b"last"));
    assert!(next_line(&mut input).unwrap().is_none());
}

/// Output shared with the test after `serve` has taken it.
#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Vec<u8>>>);

impl Shared {
    fn lines(&self) -> Vec<Value> {
        let text = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Input that gives its lines, then stays open until `out` holds `answers` lines, as an agent does until it has its
/// answers (closing the input ends the session and stops what is still running).
struct Hold {
    data: std::io::Cursor<Vec<u8>>,
    out: Shared,
    answers: usize,
}

impl std::io::Read for Hold {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.data.read(buf)?;
        if n == 0 {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while self.out.lines().len() < self.answers && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        Ok(n)
    }
}

fn serve_lines(messages: &[Value], answers: usize) -> Vec<Value> {
    let out = Shared::default();
    let input = Hold {
        data: std::io::Cursor::new(
            messages
                .iter()
                .map(|m| format!("{m}\n"))
                .collect::<String>()
                .into_bytes(),
        ),
        out: out.clone(),
        answers,
    };
    assert_eq!(serve(Fake::default(), std::io::BufReader::new(input), out.clone()), 0);
    let written = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
    assert!(!written.contains(SECRET));
    out.lines()
}

#[test]
fn serve_answers_each_request_on_its_own_line() {
    let replies = serve_lines(
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
                "name": "scrigno_run",
                "arguments": {"command": shell("printf %s \"$TOKEN\"", "echo %TOKEN%"), "env": {"TOKEN": TOKEN}},
            }}),
        ],
        3,
    );
    let mut ids: Vec<i64> = replies.iter().map(|r| r["id"].as_i64().unwrap()).collect();
    ids.sort();
    assert_eq!(ids, [1, 2, 3]);
}

#[test]
fn a_cancelled_call_is_stopped_and_gets_no_answer() {
    let started = std::time::Instant::now();
    let replies = serve_lines(
        &[
            json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {
                "name": "scrigno_run",
                "arguments": {"command": shell("sleep 30", "ping -n 30 127.0.0.1 >NUL"), "env": {"TOKEN": TOKEN}},
            }}),
            json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 9}}),
            json!({"jsonrpc": "2.0", "id": 10, "method": "ping"}),
        ],
        1,
    );
    let ids: Vec<i64> = replies.iter().map(|r| r["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, [10]);
    assert!(started.elapsed() < std::time::Duration::from_secs(15));
}

#[cfg(unix)]
#[test]
fn what_the_command_started_is_stopped_with_it() {
    let dir = std::env::temp_dir().join(format!("scrigno-mcp-tree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let marker = dir.join("still-running");
    let script = format!("(sleep 2; touch '{}') & exec sleep 30", marker.display());
    let server = Server::new(Fake::default());
    let result = call(
        &server,
        "scrigno_run",
        json!({"command": ["sh", "-c", script], "env": {"TOKEN": TOKEN}, "timeout_seconds": 1}),
    );
    assert!(text(&result).starts_with("stopped after 1 s"), "{}", text(&result));
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(!marker.exists(), "a background child outlived the timeout");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn overlapping_secrets_and_a_cut_short_stream_are_hidden_whole() {
    // two secrets sharing bytes: neither may show any part
    let (out, n, _) = conceal(b"<aXXXsecret>", &[b"XXXsecret", b"aXXX"], KEEP);
    assert_eq!((out, n), (format!("<{MARK}>"), 1));
    // a secret overlapping itself
    let (out, _, _) = conceal(b"x ababab y", &[b"abab"], KEEP);
    assert_eq!(out, format!("x {MARK} y"));
    // the output ends partway into the secret (the command was stopped mid-write)
    let (out, _, _) = conceal(b"token=hunt", &[SECRET.as_bytes()], KEEP);
    assert_eq!(out, format!("token={MARK}"));
}

#[test]
fn the_person_sees_each_word_and_where_the_command_runs() {
    let fake = Fake::default();
    let server = Server::new(fake.clone());
    let dir = std::env::temp_dir();
    let result = call(
        &server,
        "scrigno_run",
        json!({"command": ["scrigno-no-such-program", "-c", "echo $TOKEN | base64", "it's"], "env": {"TOKEN": TOKEN},
               "cwd": dir}),
    );
    assert_eq!(result["isError"], true);
    let purpose = fake.asked.lock().unwrap()[0].1.clone();
    let expected = format!(
        "scrigno mcp -- env TOKEN=scrigno://Personal/GitHub/password -- scrigno-no-such-program -c 'echo $TOKEN | base64' 'it'\\''s'    [in {}]",
        crate::cli::client::quote(&dir.display().to_string())
    );
    assert_eq!(purpose, expected);
}

#[test]
fn a_command_too_long_to_show_is_refused_before_asking() {
    let fake = Fake::default();
    let server = Server::new(fake.clone());
    let long = "x".repeat(crate::cli::protocol::MAX_PURPOSE);
    let result = call(
        &server,
        "scrigno_run",
        json!({"command": ["echo", long], "env": {"TOKEN": TOKEN}}),
    );
    assert_eq!(result["isError"], true);
    assert!(text(&result).contains("too long"), "{}", text(&result));
    assert!(fake.asked.lock().unwrap().is_empty());
}

mod hostile_input {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn no_line_makes_the_server_panic(line in any::<String>()) {
            let _ = Server::new(Fake { refuse: true, ..Fake::default() }).respond(&line);
        }

        #[test]
        fn no_tool_arguments_make_the_server_panic(
            command in proptest::collection::vec(any::<String>(), 0..4),
            name in any::<String>(),
            reference in any::<String>(),
            timeout in any::<i64>(),
        ) {
            let server = Server::new(Fake { refuse: true, ..Fake::default() });
            let args = json!({"command": command, "env": {name: reference}, "timeout_seconds": timeout});
            let _ = call(&server, "scrigno_run", args);
        }

        #[test]
        fn a_concealed_secret_never_shows(
            secret in "[0-9]{1,12}",
            pieces in proptest::collection::vec("[0-9a-z ]{0,8}", 0..8),
            keep in 0usize..200,
        ) {
            // digits never occur in the marker, so any digit run that is the secret must have come through
            let data = pieces.join(&secret);
            let (out, _, _) = conceal(data.as_bytes(), &[secret.as_bytes()], keep);
            prop_assert!(!out.contains(&secret), "{} in {}", secret, out);
        }

        #[test]
        fn no_byte_stream_makes_the_line_reader_panic(data in proptest::collection::vec(any::<u8>(), 0..4096)) {
            let mut input = &data[..];
            while let Ok(Some(_)) = next_line(&mut input) {}
        }
    }
}
