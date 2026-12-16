//! The queue between the command line's socket and the app, and the types both sides share.
//!
//! One thread per connection (see `socket`) reads a request, checks it, hands it to the app through this queue and waits
//! for the app's answer. The app (its window thread) takes requests with `take_incoming`, decides, and replies through
//! the request it was handed. Nothing in here reads the vault: the app resolves references and holds the secrets.
//!
//! This file holds what every platform shares; `socket` is the Unix socket part.
#![cfg_attr(
    not(unix),
    allow(dead_code, reason = "only the Unix socket part constructs most of these")
)]

use super::protocol::{Code, Response};
use super::reference::Reference;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

#[cfg(unix)]
mod socket;

/// How long a request waits for the person.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(60);
/// Requests that may wait for an answer at once. More are refused, so a process cannot flood the person.
pub const MAX_WAITING: usize = 4;
/// How many generations of parent processes are shown.
const CHAIN_DEPTH: usize = 8;

/// Who is on the other end of a request, as the kernel reports it.
#[derive(Clone, Debug)]
pub struct PeerInfo {
    pub pid: i32,
    pub path: String,
    /// Terminal session of the peer.
    pub session: i32,
    /// The program that started the peer (the one a script or an AI agent runs in), or the peer itself when it has
    /// no parent. Approvals are tied to this program.
    pub requester_path: String,
    pub requester_exe: Option<[u8; 32]>,
    /// The processes above the peer, nearest first.
    pub chain: Vec<(i32, String)>,
    /// The peer is this very program, the real `scrigno` command, and not something else speaking the protocol.
    pub is_scrigno: bool,
}

/// One request waiting for the app. Reply with `ok` or `fail`; dropping it unanswered makes the caller time out.
pub struct Incoming {
    pub refs: Vec<Reference>,
    /// What the caller says it is for. Untrusted text, already cleaned for display.
    pub purpose: String,
    pub peer: PeerInfo,
    pub deadline: Instant,
    reply: Sender<Response>,
}

impl Incoming {
    /// Hand over the secrets, one per reference, in order.
    pub fn ok(self, values: Vec<Zeroizing<String>>) {
        let _ = self.reply.send(Response {
            ok: true,
            values: values.iter().map(|v| (**v).clone()).collect(),
            code: String::new(),
            message: String::new(),
        });
    }

    pub fn fail(self, code: Code, message: &str) {
        let _ = self.reply.send(Response::failure(code, message));
    }

    /// A request not tied to any connection, with the channel its answer arrives on, for tests.
    #[cfg(test)]
    pub(super) fn for_test(refs: Vec<Reference>, peer: PeerInfo) -> (Incoming, std::sync::mpsc::Receiver<Response>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let incoming = Incoming {
            refs,
            purpose: "prova".into(),
            peer,
            deadline: Instant::now() + Duration::from_secs(60),
            reply: tx,
        };
        (incoming, rx)
    }
}

struct State {
    incoming: VecDeque<Incoming>,
    /// Requests handed out or queued and not yet answered.
    waiting: usize,
    running: bool,
    unlocked: bool,
    enabled: bool,
    socket: PathBuf,
    error: Option<String>,
}

type RepaintHook = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct Hub {
    state: Arc<Mutex<State>>,
    repaint: Arc<Mutex<Option<RepaintHook>>>,
    timeout: Duration,
}

impl Default for Hub {
    fn default() -> Self {
        Hub::with_timeout(PROMPT_TIMEOUT)
    }
}

impl Hub {
    pub(super) fn with_timeout(timeout: Duration) -> Self {
        Hub {
            state: Arc::new(Mutex::new(State {
                incoming: VecDeque::new(),
                waiting: 0,
                running: false,
                unlocked: false,
                enabled: false,
                socket: PathBuf::new(),
                error: None,
            })),
            repaint: Arc::new(Mutex::new(None)),
            timeout,
        }
    }

    /// Called whenever a request arrives, so the window wakes up.
    pub fn set_repaint_hook(&self, hook: impl Fn() + Send + Sync + 'static) {
        *self.repaint.lock().unwrap() = Some(Arc::new(hook));
    }

    /// Tell the hub whether the vault is unlocked, so requests made while locked are refused at once.
    pub fn set_unlocked(&self, unlocked: bool) {
        self.state.lock().unwrap().unlocked = unlocked;
    }

    pub fn is_running(&self) -> bool {
        self.state.lock().unwrap().running
    }

    pub fn error(&self) -> Option<String> {
        self.state.lock().unwrap().error.clone()
    }

    /// Requests that arrived since the last call, oldest first.
    pub fn take_incoming(&self) -> Vec<Incoming> {
        self.state.lock().unwrap().incoming.drain(..).collect()
    }

    fn repaint(&self) {
        let hook = self.repaint.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook();
        }
    }
}

/// Where the command line cannot run, nothing listens.
#[cfg(not(unix))]
impl Hub {
    pub fn start_at(&self, _path: PathBuf) {
        self.state.lock().unwrap().error = Some(
            t!(
                "The command line is not available on Windows yet.",
                "La riga di comando non è ancora disponibile su Windows."
            )
            .into(),
        );
    }

    pub fn stop(&self) {}
}
