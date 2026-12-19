//! Running one command for an agent: secrets go into its environment, its output comes back with every secret value
//! replaced by a marker, so the agent can use a secret without the secret entering its context.
//!
//! The concealment is literal: a command that prints a secret transformed (encoded, reversed, one character per line)
//! gets it past the marker. The approval window shows the command so the person can see that before saying yes.

use super::tree;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// What replaces a secret in the output.
pub const MARK: &str = "<concealed by Scrigno>";
/// The most output kept per stream, in bytes; the rest is read and thrown away so the command never blocks on it.
pub const KEEP: usize = 32 * 1024;
/// How long to wait for the output to end after the command has gone (a background child may hold it open).
const DRAIN: Duration = Duration::from_secs(2);

/// One command to run.
pub struct Spec {
    pub program: String,
    pub args: Vec<String>,
    /// Variables to add to the inherited environment; their values are the secrets to conceal.
    pub env: Vec<(String, Zeroizing<String>)>,
    pub cwd: Option<PathBuf>,
    pub timeout: Duration,
    /// Set from outside to stop the command early (the request was cancelled, or the agent went away).
    pub stop: Arc<AtomicBool>,
}

/// Why the command ended, when it did not end by itself.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    ByItself,
    TimedOut,
    Stopped,
}

/// What came of it. The output is already concealed.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The exit status, or `None` when there is none (ended by a signal, or stopped).
    pub status: Option<i32>,
    pub ended: Ended,
    pub stdout: String,
    pub stderr: String,
    /// Some output was over `KEEP` and was left out.
    pub truncated: bool,
    /// How many secret values were replaced by `MARK`.
    pub concealed: usize,
}

/// Run the command and wait for it, for the timeout, or for `stop`.
pub fn run(spec: Spec) -> std::io::Result<Outcome> {
    let mut secrets: Vec<&[u8]> = spec
        .env
        .iter()
        .map(|(_, v)| v.as_bytes())
        .filter(|v| !v.is_empty())
        .collect();
    secrets.sort();
    secrets.dedup();
    let longest = secrets.iter().map(|s| s.len()).max().unwrap_or(0);

    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in &spec.env {
        command.env(name, value.as_str());
    }
    if let Some(dir) = &spec.cwd {
        command.current_dir(dir);
    }
    tree::prepare(&mut command);
    let child = command.spawn();
    // the command object's copies of the secrets are wiped now, not when the command ends
    drop(command);
    let mut child = child?;

    // enough past `KEEP` that a secret starting before it is seen whole
    let window = KEEP + longest;
    let out = Capture::start(child.stdout.take(), window);
    let err = Capture::start(child.stderr.take(), window);

    let deadline = Instant::now() + spec.timeout;
    let (status, ended) = loop {
        if let Some(status) = child.try_wait()? {
            break (status.code(), Ended::ByItself);
        }
        let why = if spec.stop.load(Ordering::SeqCst) {
            Ended::Stopped
        } else if Instant::now() >= deadline {
            Ended::TimedOut
        } else {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        tree::stop(&mut child);
        break (None, why);
    };

    let drain_until = Instant::now() + DRAIN;
    let (out, out_more) = out.finish(drain_until);
    let (err, err_more) = err.finish(drain_until);
    let (stdout, a, cut_out) = conceal(&out, &secrets, KEEP);
    let (stderr, b, cut_err) = conceal(&err, &secrets, KEEP);
    Ok(Outcome {
        status,
        ended,
        stdout,
        stderr,
        truncated: out_more || err_more || cut_out || cut_err,
        concealed: a + b,
    })
}

/// Replace the secrets in the first `keep` bytes of `data` with `MARK`. Returns the text, how many places were
/// concealed, and whether anything past `keep` was left out.
///
/// Every byte that belongs to any occurrence of any secret is hidden, so occurrences that overlap (two secrets
/// sharing bytes, or one repeating itself) are hidden whole, and each run of hidden bytes becomes one `MARK`. When
/// `data` ends partway into what could be a secret (a stream cut short), that start is hidden too. A run that starts
/// before `keep` is hidden to its end, so no part of a secret shows at the cut. All of it happens on bytes, before
/// any text conversion.
pub fn conceal(data: &[u8], secrets: &[&[u8]], keep: usize) -> (String, usize, bool) {
    let mut hidden = vec![false; data.len()];
    for i in 0..data.len() {
        let rest = &data[i..];
        for s in secrets.iter().filter(|s| !s.is_empty()) {
            if rest.starts_with(s) {
                hidden[i..i + s.len()].fill(true);
            } else if rest.len() < s.len() && s.starts_with(rest) {
                hidden[i..].fill(true);
            }
        }
    }
    let mut out: Vec<u8> = Vec::with_capacity(data.len().min(keep));
    let (mut i, mut count) = (0, 0);
    while i < data.len() && i < keep {
        if hidden[i] {
            out.extend_from_slice(MARK.as_bytes());
            count += 1;
            while i < data.len() && hidden[i] {
                i += 1;
            }
        } else {
            out.push(data[i]);
            i += 1;
        }
    }
    let cut = i < data.len();
    (String::from_utf8_lossy(&out).into_owned(), count, cut)
}

/// Reads one output stream on its own thread, keeping the first `limit` bytes and draining the rest.
struct Capture {
    shared: Arc<Mutex<Captured>>,
}

#[derive(Default)]
struct Captured {
    data: Zeroizing<Vec<u8>>,
    more: bool,
    done: bool,
}

impl Capture {
    fn start(stream: Option<impl Read + Send + 'static>, limit: usize) -> Capture {
        let shared = Arc::new(Mutex::new(Captured::default()));
        let Some(mut stream) = stream else {
            shared.lock().unwrap_or_else(|e| e.into_inner()).done = true;
            return Capture { shared };
        };
        let writer = shared.clone();
        std::thread::spawn(move || {
            let mut chunk = Zeroizing::new([0u8; 8192]);
            loop {
                let n = match stream.read(&mut chunk[..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let mut c = writer.lock().unwrap_or_else(|e| e.into_inner());
                let room = limit.saturating_sub(c.data.len());
                c.data.extend_from_slice(&chunk[..n.min(room)]);
                if n > room {
                    c.more = true;
                }
            }
            writer.lock().unwrap_or_else(|e| e.into_inner()).done = true;
        });
        Capture { shared }
    }

    /// What was read by the end of the stream or by `until`, whichever comes first, and whether there was more.
    fn finish(self, until: Instant) -> (Zeroizing<Vec<u8>>, bool) {
        loop {
            {
                let mut c = self.shared.lock().unwrap_or_else(|e| e.into_inner());
                if c.done || Instant::now() >= until {
                    let more = c.more;
                    return (std::mem::take(&mut c.data), more);
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
