//! Black-box tests of the real `scrigno` command: the binary is run against a small stand-in for the app that speaks
//! the same protocol (4-byte length, then JSON). They check what a script sees: exit statuses, what is printed,
//! what ends up in the environment of a command started with `run`, and that nothing leaks onto a command line.

#[path = "cli/transport.rs"]
mod transport;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the stand-in app was asked, and how it answers.
struct FakeApp {
    dir: PathBuf,
    requests: Arc<Mutex<Vec<String>>>,
}

impl FakeApp {
    /// Listens in a fresh data directory and answers every request with `reply(request json)`.
    fn start(name: &str, reply: impl Fn(&str) -> String + Send + 'static) -> FakeApp {
        // a short path: Unix socket paths are limited to about 100 bytes
        let dir = std::env::temp_dir().join(format!("scrigno-bb-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let listener = transport::Listener::bind(&dir);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { break };
                let mut len = [0u8; 4];
                if s.read_exact(&mut len).is_err() {
                    continue;
                }
                let mut body = vec![0u8; u32::from_be_bytes(len) as usize];
                if s.read_exact(&mut body).is_err() {
                    continue;
                }
                let request = String::from_utf8_lossy(&body).into_owned();
                let response = reply(&request);
                seen.lock().unwrap().push(request);
                let _ = s.write_all(&(response.len() as u32).to_be_bytes());
                let _ = s.write_all(response.as_bytes());
            }
        });
        FakeApp { dir, requests }
    }

    fn scrigno(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_scrigno"))
            .args(args)
            .env("SCRIGNO_HOME", &self.dir)
            .env_remove("TOKEN")
            .output()
            .unwrap()
    }
}

impl Drop for FakeApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A command, in this platform's shell, that prints the environment variables `vars` separated by semicolons.
fn print_vars(vars: &[&str]) -> Vec<String> {
    if cfg!(windows) {
        let list: Vec<String> = vars.iter().map(|v| format!("%{v}%")).collect();
        vec!["cmd".into(), "/C".into(), format!("echo {}", list.join(";"))]
    } else {
        let format = vec!["%s"; vars.len()].join(";");
        let args: Vec<String> = vars.iter().map(|v| format!("\"${v}\"")).collect();
        vec![
            "sh".into(),
            "-c".into(),
            format!("printf '{format}' {}", args.join(" ")),
        ]
    }
}

/// A command that makes an empty file at `path`.
fn make_file(path: &str) -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd".into(), "/C".into(), format!("type nul > {path}")]
    } else {
        vec!["touch".into(), path.into()]
    }
}

fn values(vals: &[&str]) -> String {
    format!(
        r#"{{"ok":true,"values":[{}]}}"#,
        vals.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>().join(",")
    )
}

fn failure(code: &str, message: &str) -> String {
    format!(r#"{{"ok":false,"code":"{code}","message":"{message}"}}"#)
}

#[test]
fn read_prints_exactly_the_secret_and_sends_one_well_formed_request() {
    let app = FakeApp::start("read", |_| values(&["s3cret value"]));
    let out = app.scrigno(&["read", "scrigno://Personal/GitHub/password"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // not a terminal here, so no trailing newline: `$(scrigno read ...)` and pipes get the secret as it is
    assert_eq!(out.stdout, b"s3cret value");
    let seen = app.requests.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    let request: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    assert_eq!(request["v"], 1);
    assert_eq!(request["op"], "read");
    assert_eq!(
        request["refs"],
        serde_json::json!(["scrigno://Personal/GitHub/password"])
    );
}

#[test]
fn run_puts_the_secrets_in_the_environment_of_the_command_and_nowhere_else() {
    let app = FakeApp::start("run", |_| values(&["alpha-secret", "beta-secret"]));
    let command = print_vars(&["A", "B", "PLAIN"]);
    let out = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .args([
            "run",
            "--env",
            "A=scrigno://Personal/One/password",
            "--env",
            "B=scrigno://Personal/Two/password",
        ])
        .args(["--env", "PLAIN=just-text", "--"])
        .args(&command)
        .env("SCRIGNO_HOME", &app.dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let printed = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(printed.trim_end(), "alpha-secret;beta-secret;just-text");

    // one request for both, in order, naming the command (and carrying no secret: only references go out)
    let seen = app.requests.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    let request: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    assert_eq!(
        request["refs"],
        serde_json::json!(["scrigno://Personal/One/password", "scrigno://Personal/Two/password"])
    );
    // which variable gets which secret is shown too: it is part of what the person approves
    let named = format!(
        "scrigno run -- env A=scrigno://Personal/One/password B=scrigno://Personal/Two/password -- {} {}",
        command[0], command[1]
    );
    assert!(request["purpose"].as_str().unwrap().starts_with(&named));
    assert!(!seen[0].contains("alpha-secret"));
}

#[test]
fn run_leaves_with_the_exit_status_of_its_command() {
    let app = FakeApp::start("status-through", |_| values(&["x"]));
    let exit = if cfg!(windows) {
        ["cmd", "/C", "exit 7"]
    } else {
        ["sh", "-c", "exit 7"]
    };
    let out = app.scrigno(&["run", "--env", "A=scrigno://a/b/c", "--", exit[0], exit[1], exit[2]]);
    assert_eq!(out.status.code(), Some(7), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn run_reads_references_from_the_environment_and_from_an_env_file() {
    let app = FakeApp::start("envfile", |_| values(&["from-file", "from-env"]));
    let file = app.dir.join("secrets.env");
    std::fs::write(
        &file,
        "# comment\nexport FROM_FILE=\"scrigno://Lavoro/API/credenziale\"\nPLAIN=ok\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .args(["run", "--env-file"])
        .arg(&file)
        .arg("--")
        .args(print_vars(&["FROM_FILE", "FROM_ENV", "PLAIN"]))
        .env("SCRIGNO_HOME", &app.dir)
        .env("FROM_ENV", "scrigno://Lavoro/DB/password")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // the environment's reference is asked first, the file's after it; both are replaced
    let seen = app.requests.lock().unwrap().clone();
    let request: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    let refs: Vec<&str> = request["refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_str().unwrap())
        .collect();
    assert_eq!(refs.len(), 2);
    assert!(refs.contains(&"scrigno://Lavoro/API/credenziale") && refs.contains(&"scrigno://Lavoro/DB/password"));
    let printed = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(printed.trim_end().ends_with(";ok"), "{printed}");
    assert!(!printed.contains("scrigno://"), "{printed}");
}

#[test]
fn run_never_starts_the_command_when_the_secrets_are_refused() {
    let app = FakeApp::start("refused", |_| failure("denied", "request refused"));
    let marker = app.dir.join("ran");
    let touch = make_file(marker.to_str().unwrap());
    let mut args = vec!["run", "--env", "TOKEN=scrigno://Personal/GitHub/password", "--"];
    args.extend(touch.iter().map(String::as_str));
    let out = app.scrigno(&args);
    assert_eq!(out.status.code(), Some(4));
    assert!(!marker.exists(), "the command must not run without its secrets");
    assert!(String::from_utf8_lossy(&out.stderr).contains("request refused"));
    assert!(out.stdout.is_empty());
}

#[test]
fn every_failure_has_its_own_exit_status_and_prints_nothing_on_stdout() {
    for (code, status) in [
        ("locked", 3),
        ("disabled", 3),
        ("denied", 4),
        ("timeout", 4),
        ("busy", 4),
        ("not_found", 5),
        ("bad_request", 2),
        ("something_new", 1),
    ] {
        let app = FakeApp::start(&format!("code-{code}"), move |_| failure(code, "no"));
        let out = app.scrigno(&["read", "scrigno://a/b/c"]);
        assert_eq!(out.status.code(), Some(status), "{code}");
        assert!(
            out.stdout.is_empty(),
            "{code}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}

#[test]
fn a_missing_app_a_short_reply_and_bad_usage_are_reported_not_hung_on() {
    // no app listening at all
    let dir = std::env::temp_dir().join(format!("scrigno-bb-none-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let out = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .args(["read", "scrigno://a/b/c"])
        .env("SCRIGNO_HOME", &dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stderr).contains("is not running"));
    let _ = std::fs::remove_dir_all(&dir);

    // an app that answers with the wrong number of values must not be believed
    let app = FakeApp::start("short", |_| values(&[]));
    assert_eq!(app.scrigno(&["read", "scrigno://a/b/c"]).status.code(), Some(1));
    // usage errors never reach the app
    let app = FakeApp::start("usage", |_| values(&["x"]));
    assert_eq!(app.scrigno(&["read"]).status.code(), Some(2));
    assert_eq!(app.scrigno(&["read", "not-a-reference"]).status.code(), Some(2));
    assert_eq!(
        app.scrigno(&["run", "--", "true"]).status.code(),
        Some(2),
        "nothing to replace"
    );
    assert_eq!(
        app.scrigno(&["run", "--env", "A=scrigno://a/b/c"]).status.code(),
        Some(2),
        "no command"
    );
    assert!(app.requests.lock().unwrap().is_empty());
}

#[test]
fn status_and_help_work_without_secrets() {
    let app = FakeApp::start("status", |_| r#"{"ok":true,"code":"unlocked"}"#.into());
    let out = app.scrigno(&["status"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("Scrigno is unlocked"));
    let app = FakeApp::start("locked", |_| r#"{"ok":true,"code":"locked"}"#.into());
    assert_eq!(app.scrigno(&["status"]).status.code(), Some(3));
    let help = app.scrigno(&["help"]);
    assert!(help.status.success() && String::from_utf8_lossy(&help.stdout).contains("scrigno read"));
    std::thread::sleep(Duration::from_millis(10));
}

#[test]
fn the_command_speaks_the_language_chosen_in_the_app() {
    let app = FakeApp::start("lang", |_| r#"{"ok":true,"code":"unlocked"}"#.into());
    // English with no choice saved
    let out = app.scrigno(&["status"]);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "Scrigno is unlocked");
    // the app's choice is one word beside the vault, and the command reads it too
    std::fs::write(app.dir.join("language"), "it").unwrap();
    let out = app.scrigno(&["status"]);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "Scrigno è sbloccato");
    let help = app.scrigno(&["help"]);
    assert!(String::from_utf8_lossy(&help.stdout).contains("Codici di uscita"));
    let usage = app.scrigno(&["read"]);
    assert!(String::from_utf8_lossy(&usage.stderr).contains("uso: scrigno read"));
}

#[test]
fn run_refuses_a_command_too_long_to_show_whole_and_asks_nothing() {
    let app = FakeApp::start("too-long", |_| values(&["x"]));
    let long = "y".repeat(2100);
    let out = app.scrigno(&["run", "--env", "A=scrigno://a/b/c", "--", "echo", &long]);
    assert_eq!(out.status.code(), Some(2), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("too long"));
    assert!(
        app.requests.lock().unwrap().is_empty(),
        "nothing may be asked with a cut command"
    );
}

#[test]
fn mcp_runs_a_command_for_an_agent_and_hands_back_only_concealed_output() {
    use std::process::Stdio;
    let app = FakeApp::start("mcp", |_| values(&["agent-must-not-see"]));
    let command = print_vars(&["TOKEN"]);
    let messages = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "scrigno_run",
            "arguments": {"command": command, "env": {"TOKEN": "scrigno://Personal/GitHub/password"}}}}),
    ];
    let mut child = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .arg("mcp")
        .env("SCRIGNO_HOME", &app.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for m in &messages {
        writeln!(stdin, "{m}").unwrap();
    }
    // like an agent, keep the input open until both answers are in: closing it ends the session
    let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut stdout = String::new();
    for _ in 0..2 {
        std::io::BufRead::read_line(&mut reader, &mut stdout).unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!stdout.contains("agent-must-not-see"), "{stdout}");
    let replies: Vec<serde_json::Value> = stdout.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(replies.len(), 2, "{stdout}");
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    let result = &replies[1]["result"];
    assert_eq!(result["isError"], false, "{result}");
    assert!(
        result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("<concealed by Scrigno>")
    );

    // the app was asked once, for the reference, with the command as the stated purpose
    let seen = app.requests.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    let request: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    assert_eq!(
        request["refs"],
        serde_json::json!(["scrigno://Personal/GitHub/password"])
    );
    assert!(request["purpose"].as_str().unwrap().starts_with("scrigno mcp -- "));
}

/// The app tells the real command from another program by reading the image the asking process runs. A process closed
/// to others from its start would hide that, and the app would warn about its own command and remember no approval.
#[cfg(target_os = "linux")]
mod identity {
    use super::*;
    use std::sync::mpsc::{Receiver, Sender, channel};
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
}
