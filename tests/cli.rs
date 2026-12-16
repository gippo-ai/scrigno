//! Black-box tests of the real `scrigno` command: the binary is run against a small stand-in for the app that speaks
//! the same socket protocol (4-byte length, then JSON). They check what a script sees: exit statuses, what is printed,
//! what ends up in the environment of a command started with `run`, and that nothing leaks onto a command line.
#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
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
        let listener = UnixListener::bind(dir.join("cli.sock")).unwrap();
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
    let out = Command::new(env!("CARGO_BIN_EXE_scrigno"))
        .args([
            "run",
            "--env",
            "A=scrigno://Personal/One/password",
            "--env",
            "B=scrigno://Personal/Two/password",
        ])
        .args([
            "--env",
            "PLAIN=just-text",
            "--",
            "sh",
            "-c",
            r#"printf '%s|%s|%s|%s' "$A" "$B" "$PLAIN" "$$""#,
        ])
        .env("SCRIGNO_HOME", &app.dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let printed = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut parts = printed.split('|');
    assert_eq!(
        (parts.next(), parts.next(), parts.next()),
        (Some("alpha-secret"), Some("beta-secret"), Some("just-text"))
    );

    // one request for both, in order, naming the command (and carrying no secret: only references go out)
    let seen = app.requests.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    let request: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    assert_eq!(
        request["refs"],
        serde_json::json!(["scrigno://Personal/One/password", "scrigno://Personal/Two/password"])
    );
    assert!(request["purpose"].as_str().unwrap().starts_with("scrigno run -- sh -c"));
    assert!(!seen[0].contains("alpha-secret"));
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
        .args([
            "--",
            "sh",
            "-c",
            r#"printf '%s|%s|%s' "$FROM_FILE" "$FROM_ENV" "$PLAIN""#,
        ])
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
    assert!(printed.ends_with("|ok"), "{printed}");
    assert!(!printed.contains("scrigno://"), "{printed}");
}

#[test]
fn run_never_starts_the_command_when_the_secrets_are_refused() {
    let app = FakeApp::start("refused", |_| failure("denied", "request refused"));
    let marker = app.dir.join("ran");
    let out = app.scrigno(&[
        "run",
        "--env",
        "TOKEN=scrigno://Personal/GitHub/password",
        "--",
        "touch",
        marker.to_str().unwrap(),
    ]);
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
