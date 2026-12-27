//! SSH agent: answers OpenSSH over a Unix socket (a named pipe on Windows) with keys from the vault,
//! asking the person to approve each new application (the rules are in docs/THREAT_MODEL.md).
//!
//! `config` reads agent.toml, `protocol` is the wire format, `server` answers requests, and `crate::peer`
//! identifies the calling process. Nothing here depends on the user interface:
//! the window registers a repaint hook and reads the shared state.

mod config;
#[cfg(fuzzing)]
pub mod fuzz;
mod known_hosts;
mod limits;
mod protocol;
mod request;
mod server;
#[cfg(test)]
mod tests;
mod types;
pub mod usage;

pub use config::{config_path, default_config, ensure_config, read_config, select_keys, validate_config};
pub use known_hosts::servers_named;
pub use request::SignKind;
pub use types::{Activity, AgentKey, Pending, PendingKind, SignRequest};

use crate::vault::{ApprovalDuration, AuthModel};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use types::Approval;

/// How long a request waits for the person (unlock or approval).
pub const PROMPT_TIMEOUT: Duration = Duration::from_secs(60);

/// Signing requests waiting for the person at once; more are refused, so a process cannot bury a real request.
pub const MAX_PENDING: usize = 4;
/// How long a program the person refused is refused again without asking.
pub const COOLDOWN: Duration = Duration::from_secs(30);
/// Connections served at once; beyond it new ones are dropped, so idle ones cannot use up the process's file descriptors.
const MAX_CONNECTIONS: usize = 64;
/// How long a connection may sit idle before it is closed.
const IDLE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// OpenSSH servers usually stop after 6 offered keys ("SSH server six-key limit" banner).
pub const SIX_KEY_LIMIT: usize = 6;

type RepaintHook = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub struct AgentState {
    pub unlocked: bool,
    pub keys: Vec<AgentKey>,
    pub pending: Vec<Pending>,
    decisions: HashMap<u64, Option<(ApprovalDuration, bool)>>,
    approvals: Vec<Approval>,
    /// Programs the person refused lately: (path, SHA-256), and when.
    refusals: Vec<(String, Option<[u8; 32]>, crate::idle::Activity)>,
    /// Refusals logged without asking anyone, lately: (program path, reason), and when (see `log_unasked_refusal`).
    unasked_logged: Vec<(String, String, crate::idle::Activity)>,
    /// Newest first.
    pub activity: Vec<Activity>,
    /// Activity not yet written into the vault, oldest first. The window drains it.
    unsaved: Vec<Activity>,
    /// Whether RSA requests for the legacy SHA-1 `ssh-rsa` signature are answered.
    allow_sha1_rsa: bool,
    repaint: Option<RepaintHook>,
    /// How long a request waits for the person; `None` is `PROMPT_TIMEOUT` (tests shorten it).
    prompt_timeout: Option<Duration>,
    pub socket: PathBuf,
    pub running: bool,
    pub error: Option<String>,
    pub model: AuthModel,
    next_id: u64,
}

#[derive(Clone)]
pub struct Agent {
    inner: Arc<(Mutex<AgentState>, Condvar)>,
}

impl Default for Agent {
    fn default() -> Self {
        Agent {
            inner: Arc::new((Mutex::new(AgentState::default()), Condvar::new())),
        }
    }
}

/// Where the agent listens: `agent.sock` in the data directory, or a named pipe on Windows.
pub fn socket_path() -> PathBuf {
    crate::ipc::endpoint(&crate::vault::data_dir(), "agent")
}

impl Agent {
    pub fn with<R>(&self, f: impl FnOnce(&mut AgentState) -> R) -> R {
        let mut g = self.inner.0.lock().unwrap();
        f(&mut g)
    }

    fn notify(&self) {
        self.inner.1.notify_all();
    }

    /// Apply the person's settings: who one approval covers, and whether SHA-1 RSA signatures are answered.
    pub fn set_policy(&self, model: AuthModel, allow_sha1_rsa: bool) {
        self.with(|s| {
            s.model = model;
            s.allow_sha1_rsa = allow_sha1_rsa;
        });
    }

    /// Activity that has not been stored in the vault yet, oldest first (and forget it here).
    pub fn take_unsaved_activity(&self) -> Vec<Activity> {
        self.with(|s| std::mem::take(&mut s.unsaved))
    }

    /// Whether there is activity waiting to be stored.
    pub fn has_unsaved_activity(&self) -> bool {
        self.with(|s| !s.unsaved.is_empty())
    }

    /// Put activity back after a failed attempt to store it.
    pub fn restore_unsaved_activity(&self, mut entries: Vec<Activity>) {
        self.with(|s| {
            entries.append(&mut s.unsaved);
            s.unsaved = entries;
        });
    }

    /// Show the stored history (oldest first) followed by whatever has not been stored yet.
    pub fn seed_activity(&self, stored: &[Activity]) {
        self.with(|s| {
            let mut all: Vec<Activity> = stored.iter().chain(s.unsaved.iter()).cloned().collect();
            all.reverse();
            all.truncate(200);
            s.activity = all;
        });
    }

    /// How long a request waits for the person before it is answered with a failure.
    fn prompt_timeout(&self) -> Duration {
        self.with(|s| s.prompt_timeout.unwrap_or(PROMPT_TIMEOUT))
    }

    #[cfg(test)]
    pub(super) fn set_prompt_timeout(&self, timeout: Duration) {
        self.with(|s| s.prompt_timeout = Some(timeout));
    }

    /// Called whenever the agent has something new to show (a request, an activity line).
    pub fn set_repaint_hook(&self, hook: impl Fn() + Send + Sync + 'static) {
        self.with(|s| s.repaint = Some(Arc::new(hook)));
    }

    /// How many standing approvals are in force.
    pub fn approval_count(&self) -> usize {
        self.with(|s| {
            s.approvals.retain(|a| !a.expired());
            s.approvals.len()
        })
    }

    /// Forget every standing approval: the next request from anyone is asked again.
    pub fn revoke_all(&self) {
        self.with(|s| s.approvals.clear());
    }

    pub fn set_unlocked(&self, unlocked: bool, keys: Vec<AgentKey>) {
        self.with(|s| {
            s.unlocked = unlocked;
            s.keys = keys;
            if !unlocked {
                s.approvals.retain(|a| !a.until_lock);
            }
        });
        self.notify();
    }

    pub fn decide(&self, id: u64, approve: bool, duration: ApprovalDuration, all_apps: bool) {
        self.with(|s| {
            // an answer to a request that already ran out (or was withdrawn at lock) has no one waiting for it
            if s.pending.iter().any(|p| p.id == id) {
                s.decisions
                    .insert(id, if approve { Some((duration, all_apps)) } else { None });
                s.pending.retain(|p| p.id != id);
            }
        });
        self.notify();
    }

    #[expect(
        dead_code,
        reason = "cancel hook for pending unlock requests; not wired to a UI action yet"
    )]
    pub fn dismiss_unlock_requests(&self) {
        self.with(|s| s.pending.retain(|p| !matches!(p.kind, PendingKind::Unlock)));
        self.notify();
    }

    pub fn start(&self) {
        self.start_at(socket_path());
    }

    /// Listen on `path` (`socket_path()` for the real agent).
    pub fn start_at(&self, path: PathBuf) {
        if self.with(|s| s.running) {
            return;
        }
        match crate::ipc::bind(&path) {
            Ok(listener) => {
                self.with(|s| {
                    s.running = true;
                    s.error = None;
                    s.socket = path.clone();
                });
                let me = self.clone();
                let active = Arc::new(AtomicUsize::new(0));
                std::thread::spawn(move || {
                    for conn in listener.incoming() {
                        if !me.with(|s| s.running) {
                            break;
                        }
                        match conn {
                            Ok(stream) => {
                                // too many open at once: drop this one rather than hold yet another descriptor and thread
                                if active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                                    continue;
                                }
                                active.fetch_add(1, Ordering::SeqCst);
                                let (me2, active2) = (me.clone(), active.clone());
                                let spawned = std::thread::Builder::new().spawn(move || {
                                    let _ = stream.set_read_timeout(Some(IDLE_TIMEOUT));
                                    // a client that never reads its replies must not hold a slot for ever either
                                    let _ = stream.set_write_timeout(Some(IDLE_TIMEOUT));
                                    me2.serve(stream);
                                    active2.fetch_sub(1, Ordering::SeqCst);
                                });
                                // no thread to be had: drop this connection rather than the whole agent
                                if spawned.is_err() {
                                    active.fetch_sub(1, Ordering::SeqCst);
                                }
                            }
                            // out of descriptors or similar: wait a moment instead of spinning on the error
                            Err(_) => std::thread::sleep(Duration::from_millis(50)),
                        }
                    }
                });
            }
            Err(e) => {
                self.with(|s| s.error = Some(tf!("Cannot start the agent: {e}", "Impossibile avviare l'agente: {e}")))
            }
        }
    }

    pub fn stop(&self) {
        let path = self.with(|s| {
            s.running = false;
            s.socket.clone()
        });
        // wake the accept loop so it notices, and remove the socket
        crate::ipc::close(&path);
    }

    fn repaint(&self) {
        if let Some(hook) = self.with(|s| s.repaint.clone()) {
            hook();
        }
    }
}
