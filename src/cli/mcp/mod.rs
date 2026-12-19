//! `scrigno mcp`: a Model Context Protocol server on standard input and output, so an AI agent can use the person's
//! secrets without ever seeing them.
//!
//! It offers two tools. `scrigno_status` says whether Scrigno is unlocked. `scrigno_run` starts a command with
//! `scrigno://` references resolved into its environment, after the person approves in the Scrigno window like any
//! other command-line request, and returns the command's output with every secret value replaced by a marker
//! (`run`). There is no tool that returns a secret, on purpose: the value would end up in the model's context.
//!
//! It is only a client of the app's command-line socket, like `scrigno run`: the app's rules (`broker`) apply
//! unchanged, and the program that started `scrigno mcp` (the agent) is the one named in the prompt.
//!
//! The protocol is JSON-RPC 2.0, one message per line (<https://modelcontextprotocol.io/specification>). Requests
//! are answered on their own threads, so a slow approval does not hold up `ping` or a second call.

mod catalog;
mod request;
mod run;
#[cfg(test)]
mod tests;
mod tree;

use super::client::{Failure, read_values, request};
use super::protocol::{Request, VERSION};
use catalog::{initialize, tools};
use request::{RunRequest, report};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

/// Protocol revisions this server speaks, newest first. The tools it offers are the same in all of them.
/// (2025-03-26 is left out: it asks servers to take batches of messages, which this one does not.)
pub const PROTOCOL_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];
/// The longest message accepted, in bytes.
const MAX_LINE: usize = 1024 * 1024;
/// How many tool calls may run at once.
const MAX_CALLS: usize = 4;

/// Where the secrets come from: the running app, or a stand-in in tests.
pub trait Backend: Send + Sync + 'static {
    /// Whether Scrigno is unlocked.
    fn unlocked(&self) -> Result<bool, Failure>;
    /// The secrets named by `refs`, in order, all or nothing, once the person has approved. Setting `stop` gives up the
    /// wait, which withdraws the question from the window.
    fn read(&self, refs: &[String], purpose: &str, stop: &AtomicBool) -> Result<Vec<Zeroizing<String>>, Failure>;
}

/// The running Scrigno app, over its command-line socket.
pub struct App;

impl Backend for App {
    fn unlocked(&self) -> Result<bool, Failure> {
        let req = Request {
            v: VERSION,
            op: "status".into(),
            refs: vec![],
            purpose: String::new(),
        };
        Ok(request(&super::socket_path(), &req, &AtomicBool::new(false))?.code == "unlocked")
    }

    fn read(&self, refs: &[String], purpose: &str, stop: &AtomicBool) -> Result<Vec<Zeroizing<String>>, Failure> {
        read_values(&super::socket_path(), refs, purpose, stop)
    }
}

/// What one incoming line asks for.
pub enum Action {
    /// Answer at once with this message.
    Reply(Value),
    /// Run a tool, then answer request `id` with its result.
    Call { id: Value, name: String, args: Value },
    /// The agent cancelled the request with this id (as JSON text): stop it, and send it no answer.
    Cancel(String),
    /// Nothing to answer (a notification, or a response to a request this server never makes).
    Nothing,
}

pub struct Server<B> {
    backend: B,
}

impl<B: Backend> Server<B> {
    pub fn new(backend: B) -> Self {
        Server { backend }
    }

    /// Read one line and decide what to do, without blocking.
    pub fn handle(&self, line: &str) -> Action {
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            return Action::Reply(error(Value::Null, -32700, "Parse error"));
        };
        let Some(msg) = msg.as_object() else {
            return Action::Reply(error(Value::Null, -32600, "Invalid Request"));
        };
        if msg.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Action::Reply(error(Value::Null, -32600, "Invalid Request"));
        }
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            // a response (we send no requests) or nonsense with no way to answer it
            return match msg.get("id") {
                Some(id) if is_id(id) && !msg.contains_key("result") && !msg.contains_key("error") => {
                    Action::Reply(error(id.clone(), -32600, "Invalid Request"))
                }
                _ => Action::Nothing,
            };
        };
        let id = match msg.get("id") {
            None if method == "notifications/cancelled" => {
                let params = msg.get("params");
                return match params.and_then(|p| p.get("requestId")).filter(|id| is_id(id)) {
                    Some(id) => Action::Cancel(id.to_string()),
                    None => Action::Nothing,
                };
            }
            None => return Action::Nothing,
            Some(id) if is_id(id) => id.clone(),
            Some(_) => return Action::Reply(error(Value::Null, -32600, "Invalid Request")),
        };
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match method {
            "initialize" => Action::Reply(result(id, initialize(&params))),
            "ping" => Action::Reply(result(id, json!({}))),
            "tools/list" => Action::Reply(result(id, json!({ "tools": tools() }))),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
                if !["scrigno_status", "scrigno_run"].contains(&name) {
                    return Action::Reply(error(id, -32602, &format!("Unknown tool: {name}")));
                }
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                Action::Call {
                    id,
                    name: name.to_string(),
                    args,
                }
            }
            _ => Action::Reply(error(id, -32601, "Method not found")),
        }
    }

    /// Run a tool and return its result (blocks while the person decides and while the command runs). Setting
    /// `stop` stops the command, or keeps it from starting.
    pub fn call(&self, name: &str, args: &Value, stop: &Arc<AtomicBool>) -> Value {
        match name {
            "scrigno_status" => match self.backend.unlocked() {
                Ok(true) => tool_result(t!("Scrigno is unlocked.", "Scrigno è sbloccato.").into(), false),
                Ok(false) => tool_result(
                    t!(
                        "Scrigno is locked: ask the person to unlock it.",
                        "Scrigno è bloccato: chiedi alla persona di sbloccarlo."
                    )
                    .into(),
                    false,
                ),
                Err(f) => tool_result(f.message, true),
            },
            _ => self.run_tool(args, stop),
        }
    }

    /// `handle` and, for a tool call, `call`, one after the other: the answer to one line, if any.
    #[cfg(any(test, fuzzing))]
    pub fn respond(&self, line: &str) -> Option<Value> {
        match self.handle(line) {
            Action::Reply(v) => Some(v),
            Action::Call { id, name, args } => Some(result(id, self.call(&name, &args, &Arc::default()))),
            Action::Cancel(_) | Action::Nothing => None,
        }
    }

    fn run_tool(&self, args: &Value, stop: &Arc<AtomicBool>) -> Value {
        let (req, purpose) = match RunRequest::parse(args).and_then(|r| r.purpose().map(|p| (r, p))) {
            Ok(r) => r,
            Err(e) => return tool_result(e, true),
        };
        let refs: Vec<String> = req.env.iter().map(|(_, r)| r.clone()).collect();
        let values = match self.backend.read(&refs, &purpose, stop) {
            Ok(v) if v.len() == refs.len() => v,
            Ok(_) => {
                return tool_result(
                    t!("inconsistent answer from Scrigno", "risposta di Scrigno incoerente").into(),
                    true,
                );
            }
            Err(f) => return tool_result(f.message, true),
        };
        if stop.load(Ordering::SeqCst) {
            return tool_result(t!("cancelled", "annullata").into(), true);
        }
        let env = req.env.into_iter().map(|(name, _)| name).zip(values).collect();
        let mut words = req.command.into_iter();
        let program = words.next().unwrap_or_default();
        let spec = run::Spec {
            program: program.clone(),
            args: words.collect(),
            env,
            cwd: req.cwd,
            timeout: req.timeout,
            stop: stop.clone(),
        };
        match run::run(spec) {
            Ok(o) => {
                let failed = o.ended != run::Ended::ByItself || o.status != Some(0);
                tool_result(report(&o, req.timeout), failed)
            }
            Err(e) => tool_result(
                tf!("cannot start “{program}”: {e}", "impossibile avviare «{program}»: {e}"),
                true,
            ),
        }
    }
}

fn is_id(v: &Value) -> bool {
    v.is_string() || v.is_i64() || v.is_u64()
}

fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool_result(text: String, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

/// One line of input, at most `MAX_LINE` bytes.
enum Line {
    Text(Vec<u8>),
    TooLong,
}

/// The next line, without its line ending; a longer one is read to its end and thrown away.
fn next_line<R: BufRead>(input: &mut R) -> std::io::Result<Option<Line>> {
    let mut buf = Vec::new();
    if std::io::Read::take(&mut *input, MAX_LINE as u64 + 1).read_until(b'\n', &mut buf)? == 0 {
        return Ok(None);
    }
    if buf.last() != Some(&b'\n') && buf.len() > MAX_LINE {
        loop {
            let mut rest = Vec::new();
            let n = std::io::Read::take(&mut *input, 64 * 1024).read_until(b'\n', &mut rest)?;
            if n == 0 || rest.last() == Some(&b'\n') {
                return Ok(Some(Line::TooLong));
            }
        }
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    Ok(Some(Line::Text(buf)))
}

/// Write one message. serde_json escapes every newline inside strings, so one message is one line.
fn send<W: Write>(output: &Mutex<W>, msg: &Value) {
    let mut out = output.lock().unwrap_or_else(|e| e.into_inner());
    let _ = writeln!(out, "{msg}").and_then(|()| out.flush());
}

/// Counts a running call, and stops counting it however the call ends (a panic included).
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Serve on `input` and `output` until the input ends. Then the calls still running are stopped (the agent that
/// asked for them is gone) and waited for.
pub fn serve<B: Backend>(backend: B, mut input: impl BufRead, output: impl Write + Send + 'static) -> i32 {
    let server = Arc::new(Server::new(backend));
    let output = Arc::new(Mutex::new(output));
    let running = Arc::new(AtomicUsize::new(0));
    // the stop switch of each call still running, by request id
    let calls: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>> = Arc::default();
    let mut workers = Vec::new();
    loop {
        let line = match next_line(&mut input) {
            Ok(Some(Line::Text(l))) => l,
            Ok(Some(Line::TooLong)) => {
                send(&output, &error(Value::Null, -32600, "Message too large"));
                continue;
            }
            Ok(None) | Err(_) => break,
        };
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(line) = std::str::from_utf8(&line) else {
            send(&output, &error(Value::Null, -32700, "Parse error"));
            continue;
        };
        match server.handle(line) {
            Action::Reply(msg) => send(&output, &msg),
            Action::Nothing => {}
            Action::Cancel(id) => {
                if let Some(stop) = calls.lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
                    stop.store(true, Ordering::SeqCst);
                }
            }
            Action::Call { id, name, args } => {
                if running.fetch_add(1, Ordering::SeqCst) >= MAX_CALLS {
                    running.fetch_sub(1, Ordering::SeqCst);
                    let busy = t!(
                        "too many calls at once: wait for one to finish",
                        "troppe chiamate insieme: aspetta che una finisca"
                    );
                    send(&output, &result(id, tool_result(busy.into(), true)));
                    continue;
                }
                let slot = Slot(running.clone());
                let key = id.to_string();
                let stop = Arc::new(AtomicBool::new(false));
                calls
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key.clone(), stop.clone());
                let (server, output, calls) = (server.clone(), output.clone(), calls.clone());
                workers.push(std::thread::spawn(move || {
                    let _slot = slot;
                    let answer = result(id, server.call(&name, &args, &stop));
                    calls.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
                    // a cancelled request gets no answer
                    if !stop.load(Ordering::SeqCst) {
                        send(&output, &answer);
                    }
                }));
                workers.retain(|w| !w.is_finished());
            }
        }
    }
    for stop in calls.lock().unwrap_or_else(|e| e.into_inner()).values() {
        stop.store(true, Ordering::SeqCst);
    }
    for w in workers {
        let _ = w.join();
    }
    0
}

/// `scrigno mcp`: serve the running app to the agent that started this process.
pub fn main(args: &[String]) -> Result<(), Failure> {
    if !args.is_empty() {
        return Err(Failure {
            status: 2,
            message: t!("usage: scrigno mcp", "uso: scrigno mcp").into(),
        });
    }
    let stdin = std::io::stdin();
    serve(App, stdin.lock(), std::io::stdout());
    Ok(())
}

/// For the fuzzer: a stream of lines, answered by a server whose app refuses everything (so nothing is ever started).
#[cfg(fuzzing)]
pub fn fuzz_lines(data: &[u8]) {
    struct Refuse;
    impl Backend for Refuse {
        fn unlocked(&self) -> Result<bool, Failure> {
            Ok(false)
        }
        fn read(&self, _: &[String], _: &str, _: &AtomicBool) -> Result<Vec<Zeroizing<String>>, Failure> {
            Err(Failure {
                status: 4,
                message: "denied".into(),
            })
        }
    }
    let server = Server::new(Refuse);
    let mut input = data;
    while let Ok(Some(line)) = next_line(&mut input) {
        if let Line::Text(l) = line {
            let _ = server.respond(&String::from_utf8_lossy(&l));
        }
    }
}
