//! The queue between a local endpoint and the app, and the types both sides share. The command line and the browser each
//! have one: a `Service` says what is asked, what is answered, and what is refused before the app is troubled with it.
//!
//! One thread per connection (see `socket`) reads a request, checks it, hands it to the app through this queue and waits
//! for the app's answer. The app (its window thread) takes requests with `take_incoming`, decides, and replies through
//! the request it was handed. Nothing in here reads the vault: the app finds and holds the secrets.
//!
//! This file holds the queue and the types; `socket` is the part that listens (`crate::ipc`).

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wire::Code;

pub mod client;
mod socket;
pub use socket::requester_of;
pub mod wire;

/// How long a request waits for the person.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(60);
/// Requests that may wait for an answer at once. More are refused, so a process cannot flood the person.
pub const MAX_WAITING: usize = 4;
/// How many generations of parent processes are shown.
const CHAIN_DEPTH: usize = 8;

/// What one endpoint is for.
pub trait Service: Send + Sync + 'static {
    type Request: DeserializeOwned;
    /// A request that passed `check`, as the app sees it.
    type Question: Send;
    type Response: Serialize + Send;

    /// Turn a request into a question for the app, or answer it at once. `enabled`: this service is switched on;
    /// `unlocked`: the vault is open.
    fn check(req: Self::Request, enabled: bool, unlocked: bool) -> Result<Self::Question, Box<Self::Response>>;

    fn failure(code: Code, message: &str) -> Self::Response;

    /// What to tell the person when the endpoint cannot be opened.
    fn cannot_start(error: &std::io::Error) -> String;

    /// Who started the peer, given the processes above it, nearest first.
    fn requester(chain: &[(i32, String)]) -> (String, Option<[u8; 32]>) {
        requester_of(chain)
    }
}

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
pub struct Incoming<S: Service> {
    /// Different for every request, so the window can tell one from the next even when the same process asks for the
    /// same thing again (`scrigno mcp` makes all of an agent's requests from one process).
    pub serial: u64,
    pub question: S::Question,
    pub peer: PeerInfo,
    pub deadline: Instant,
    reply: Sender<S::Response>,
    /// Set when the caller hangs up before the answer: nobody is waiting for it any more.
    gone: Arc<AtomicBool>,
}

/// The next request number.
fn next_serial() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl<S: Service> Incoming<S> {
    fn new(question: S::Question, peer: PeerInfo, wait: Duration, reply: Sender<S::Response>) -> Self {
        Incoming {
            serial: next_serial(),
            question,
            peer,
            deadline: Instant::now() + wait,
            reply,
            gone: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The caller hung up: asking the person about it now would be asking for no one.
    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::SeqCst)
    }

    /// Mark the request as abandoned by its caller, as the connection's thread does when it sees the caller hang up.
    #[cfg(test)]
    pub(crate) fn hang_up(&self) {
        self.gone.store(true, Ordering::SeqCst);
    }

    /// The flag the connection's thread sets, for a test to hang up after the request was handed over.
    #[cfg(test)]
    pub(crate) fn gone_flag(&self) -> Arc<AtomicBool> {
        self.gone.clone()
    }

    pub fn answer(self, response: S::Response) {
        let _ = self.reply.send(response);
    }

    pub fn fail(self, code: Code, message: &str) {
        self.answer(S::failure(code, message));
    }

    /// A request nobody waits for the answer to: what the screenshot mode shows in the approval window.
    pub fn detached(question: S::Question, peer: PeerInfo) -> Self {
        let (reply, _) = std::sync::mpsc::channel();
        Incoming::new(question, peer, Duration::from_secs(600), reply)
    }

    /// A request not tied to any connection, with the channel its answer arrives on, for tests.
    #[cfg(test)]
    pub(crate) fn for_test(question: S::Question, peer: PeerInfo) -> (Self, std::sync::mpsc::Receiver<S::Response>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (Incoming::new(question, peer, Duration::from_secs(60), tx), rx)
    }
}

struct State<S: Service> {
    incoming: VecDeque<Incoming<S>>,
    /// Requests handed out or queued and not yet answered.
    waiting: usize,
    running: bool,
    unlocked: bool,
    enabled: bool,
    socket: PathBuf,
    error: Option<String>,
}

type RepaintHook = Arc<dyn Fn() + Send + Sync>;

pub struct Hub<S: Service> {
    state: Arc<Mutex<State<S>>>,
    repaint: Arc<Mutex<Option<RepaintHook>>>,
    timeout: Duration,
}

// by hand: a derived `Clone` would ask it of the service too
impl<S: Service> Clone for Hub<S> {
    fn clone(&self) -> Self {
        Hub {
            state: self.state.clone(),
            repaint: self.repaint.clone(),
            timeout: self.timeout,
        }
    }
}

impl<S: Service> Default for Hub<S> {
    fn default() -> Self {
        Hub::with_timeout(PROMPT_TIMEOUT)
    }
}

impl<S: Service> Hub<S> {
    pub(crate) fn with_timeout(timeout: Duration) -> Self {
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
    pub fn take_incoming(&self) -> Vec<Incoming<S>> {
        self.state.lock().unwrap().incoming.drain(..).collect()
    }

    fn repaint(&self) {
        let hook = self.repaint.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook();
        }
    }
}
