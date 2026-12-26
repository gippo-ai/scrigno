//! The whole path in one process: a real socket and hub, the broker deciding, the client commands asking, and a
//! stand-in for the person answering the prompts.

use super::broker::{Broker, Grant};
use super::client::{Failure, read_values, request};
use super::hub::Hub;
use super::protocol::{Request, VERSION};
use crate::hub::wire::MAX_MESSAGE;
use crate::vault::{Category, Item, VaultData};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Whether nothing answers at `socket` any more (a pipe goes when the thread that served it has woken up and let go).
fn nothing_listens(socket: &std::path::Path) -> bool {
    (0..60).any(|_| {
        crate::ipc::connect(socket).is_err() || {
            std::thread::sleep(Duration::from_millis(50));
            false
        }
    })
}

fn data() -> VaultData {
    let mut d = VaultData::new("t");
    let v = d.vaults[0].id.clone();
    let mut login = Item::new(Category::Login, &v);
    login.title = "GitHub".into();
    login.password = "pw-github".into();
    login.cli_access = true;
    let mut hidden = Item::new(Category::Login, &v);
    hidden.title = "Banca".into();
    hidden.password = "pw-banca".into();
    d.items.extend([login, hidden]);
    d
}

/// A running hub plus the thread that plays the app: it feeds requests to a broker and lets `decide` answer prompts.
struct Setup {
    hub: Hub,
    socket: PathBuf,
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// "item › field @ requester chain" for each prompt the person was shown.
    prompts: Arc<Mutex<Vec<String>>>,
}

impl Setup {
    fn start(name: &str, timeout: Duration, decide: impl Fn(&str) -> Option<Grant> + Send + 'static) -> Setup {
        Setup::start_with(data(), name, timeout, decide)
    }

    fn start_with(
        vault: VaultData,
        name: &str,
        timeout: Duration,
        decide: impl Fn(&str) -> Option<Grant> + Send + 'static,
    ) -> Setup {
        // a short path of its own: Unix socket paths are limited to about 100 bytes
        let dir = std::env::temp_dir().join(format!("scrigno-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = crate::ipc::endpoint(&dir, "cli");
        let hub = Hub::with_timeout(timeout);
        hub.set_unlocked(true);
        hub.start_at(socket.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let prompts = Arc::new(Mutex::new(Vec::new()));
        let (h, s, p) = (hub.clone(), stop.clone(), prompts.clone());
        let thread = std::thread::spawn(move || {
            let (data, mut broker) = (vault, Broker::default());
            while !s.load(Ordering::SeqCst) {
                broker.intake(h.take_incoming(), &data);
                while let Some(prompt) = broker.front() {
                    let text = format!(
                        "{} @ {} (scrigno: {})",
                        prompt
                            .secrets
                            .iter()
                            .map(|x| format!("{} › {}", x.item, x.field))
                            .collect::<Vec<_>>()
                            .join(", "),
                        prompt.peer.path,
                        prompt.peer.is_scrigno
                    );
                    p.lock().unwrap().push(text.clone());
                    let answer = decide(&text);
                    broker.decide(answer);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        Setup {
            hub,
            socket,
            dir,
            stop,
            thread: Some(thread),
            prompts,
        }
    }

    fn read(&self, refs: &[&str]) -> Result<Vec<String>, Failure> {
        let refs: Vec<String> = refs.iter().map(|r| r.to_string()).collect();
        read_values(&self.socket, &refs, "test", &AtomicBool::new(false))
            .map(|v| v.iter().map(|s| s.to_string()).collect())
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.hub.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const GITHUB: &str = "scrigno://Personal/GitHub/password";

#[test]
fn an_approved_request_returns_the_secret_and_the_person_saw_who_asked() {
    let s = Setup::start("ok", Duration::from_secs(5), |_| Some(Grant::Once));
    assert_eq!(s.read(&[GITHUB]).unwrap(), vec!["pw-github"]);
    let seen = s.prompts.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("GitHub › password @ "), "{}", seen[0]);
    // the peer was this very program, identified by the kernel
    assert!(seen[0].ends_with("(scrigno: true)"), "{}", seen[0]);
}

#[test]
fn wrong_names_a_refusal_and_a_locked_vault_are_told_apart() {
    let s = Setup::start("fail", Duration::from_secs(5), |_| None);
    // an item that is not enabled looks exactly like one that does not exist, and nobody is asked
    for name in [
        "scrigno://Personal/Banca/password",
        "scrigno://Personal/Nessuno/password",
    ] {
        let f = s.read(&[name]).err().unwrap();
        assert_eq!(f.status, 5);
        assert!(f.message.contains("not found"), "{}", f.message);
    }
    assert!(s.prompts.lock().unwrap().is_empty());

    // the person says no
    assert_eq!(s.read(&[GITHUB]).err().unwrap().status, 4);
    assert_eq!(s.prompts.lock().unwrap().len(), 1);
    // and the same requester is turned away for a while without being put to the person again
    let f = s.read(&[GITHUB]).err().unwrap();
    assert_eq!(f.status, 4);
    assert!(f.message.contains("refused a moment ago"), "{}", f.message);
    assert_eq!(s.prompts.lock().unwrap().len(), 1);

    // locked: refused at once, without reaching the app
    s.hub.set_unlocked(false);
    assert_eq!(s.read(&[GITHUB]).err().unwrap().status, 3);
    assert_eq!(s.prompts.lock().unwrap().len(), 1);
}

#[test]
fn status_reports_the_lock_state_and_a_stopped_hub_is_not_there() {
    let s = Setup::start("status", Duration::from_secs(5), |_| Some(Grant::Once));
    let ask = || {
        let reply = request(
            &s.socket,
            &Request {
                v: VERSION,
                op: "status".into(),
                refs: vec![],
                purpose: String::new(),
            },
            &AtomicBool::new(false),
        )
        .unwrap();
        reply.code.clone()
    };
    assert_eq!(ask(), "unlocked");
    s.hub.set_unlocked(false);
    assert_eq!(ask(), "locked");
    s.hub.stop();
    assert!(nothing_listens(&s.socket), "the socket is gone");
    assert_eq!(s.read(&[GITHUB]).err().unwrap().status, 3);
    assert!(!s.hub.is_running());
}

#[test]
fn nobody_answering_ends_in_a_timeout_and_the_hub_recovers() {
    // the person never answers: the stand-in is not even consulted before the request times out
    let never = Setup::start("timeout", Duration::from_millis(250), |_| {
        std::thread::sleep(Duration::from_secs(1));
        None
    });
    let f = never.read(&[GITHUB]).err().unwrap();
    assert_eq!(f.status, 4);
    assert!(f.message.contains("no answer"), "{}", f.message);
}

#[test]
fn too_many_waiting_requests_are_turned_away_at_the_door() {
    let slow = Setup::start("busy", Duration::from_millis(400), |_| {
        std::thread::sleep(Duration::from_secs(1));
        None
    });
    let sock = slow.socket.clone();
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let sock = sock.clone();
            std::thread::spawn(move || {
                read_values(&sock, &[GITHUB.to_string()], "t", &AtomicBool::new(false))
                    .err()
                    .map(|f| f.message)
            })
        })
        .collect();
    let messages: Vec<String> = threads.into_iter().filter_map(|t| t.join().unwrap()).collect();
    assert_eq!(messages.len(), 8, "nobody got a secret");
    assert!(messages.iter().any(|m| m.contains("too many requests")), "{messages:?}");
}

#[test]
fn malformed_and_oversized_requests_are_refused_cleanly() {
    use std::io::{Read, Write};
    let s = Setup::start("bad", Duration::from_secs(5), |_| Some(Grant::Once));
    let ask_raw = |bytes: &[u8]| {
        let mut c = crate::ipc::connect(&s.socket).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let _ = c.write_all(bytes);
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    };
    // a length far over the limit, and then not even JSON
    assert!(ask_raw(&((MAX_MESSAGE as u32 + 1).to_be_bytes())).contains("bad_request"));
    assert!(ask_raw(&[0, 0, 0, 3, b'a', b'b', b'c']).contains("bad_request"));
    // wrong version, unknown operation, no references, a reference that does not parse
    for (v, op, refs) in [
        (99, "read", vec![GITHUB]),
        (VERSION, "launch", vec![]),
        (VERSION, "read", vec![]),
        (VERSION, "read", vec!["nope"]),
    ] {
        let r = request(
            &s.socket,
            &Request {
                v,
                op: op.into(),
                refs: refs.iter().map(|r| r.to_string()).collect(),
                purpose: String::new(),
            },
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(!r.ok && r.code == "bad_request", "{v} {op}: {r:?}");
    }
    assert!(s.prompts.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn the_socket_is_for_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let s = Setup::start("perm", Duration::from_secs(5), |_| Some(Grant::Once));
    assert_eq!(
        std::fs::metadata(&s.socket).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn a_batch_is_one_prompt_and_all_or_nothing() {
    let mut d = data();
    let v = d.vaults[0].id.clone();
    let mut api = Item::new(Category::ApiCredential, &v);
    api.title = "Stripe".into();
    api.cli_access = true;
    api.fields[0].value = "sk_test".into();
    d.items.push(api);
    let s = Setup::start_with(d, "batch", Duration::from_secs(5), |_| Some(Grant::Once));

    // two enabled secrets: one prompt naming both, and both values come back in order
    let both = s.read(&[GITHUB, "scrigno://Personal/Stripe/credential"]).unwrap();
    assert_eq!(both, vec!["pw-github", "sk_test"]);
    let seen = s.prompts.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0].starts_with("GitHub › password, Stripe › credential @ "),
        "{}",
        seen[0]
    );

    // one good and one unknown name: nothing at all comes back, and nobody is asked
    let f = s.read(&[GITHUB, "scrigno://Personal/Nessuno/password"]).err().unwrap();
    assert_eq!(f.status, 5);
    assert_eq!(s.prompts.lock().unwrap().len(), 1);
}

#[test]
fn a_caller_that_hangs_up_while_waiting_withdraws_its_request() {
    let dir = std::env::temp_dir().join(format!("scrigno-cli-hangup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = crate::ipc::endpoint(&dir, "cli");
    let hub = Hub::with_timeout(Duration::from_secs(30));
    hub.set_unlocked(true);
    hub.start_at(socket.clone());
    let mut client = crate::ipc::connect(&socket).unwrap();
    let ask = Request {
        v: VERSION,
        op: "read".into(),
        refs: vec![GITHUB.into()],
        purpose: "test".into(),
    };
    super::protocol::write_message(&mut client, &ask).unwrap();
    let waiting = (0..200)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            hub.take_incoming().pop()
        })
        .expect("the request reaches the app");
    assert!(!waiting.is_gone(), "still there while the caller waits");
    // the caller gives up (an agent cancelled, a script was stopped) long before the 30 second deadline
    drop(client);
    let withdrawn = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        waiting.is_gone()
    });
    assert!(withdrawn, "the window must stop asking for someone who has left");
    hub.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_request_that_runs_out_of_time_is_withdrawn_and_wakes_the_window() {
    // the window draws nothing new on its own: without a wake-up, a request nobody answered stays on screen
    let dir = std::env::temp_dir().join(format!("scrigno-cli-expire-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = crate::ipc::endpoint(&dir, "cli");
    let hub = Hub::with_timeout(Duration::from_millis(300));
    let wakes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = wakes.clone();
    hub.set_repaint_hook(move || {
        counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    hub.set_unlocked(true);
    hub.start_at(socket.clone());
    let mut client = crate::ipc::connect(&socket).unwrap();
    let ask = Request {
        v: VERSION,
        op: "read".into(),
        refs: vec![GITHUB.into()],
        purpose: "test".into(),
    };
    super::protocol::write_message(&mut client, &ask).unwrap();
    let waiting = (0..200)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            hub.take_incoming().pop()
        })
        .expect("the request reaches the app");
    let woken_on_arrival = wakes.load(std::sync::atomic::Ordering::SeqCst);
    let reply: super::protocol::Response = super::protocol::read_message(&mut client).unwrap();
    assert!(!reply.ok);
    assert!(waiting.is_gone(), "the window must drop what nobody waits for any more");
    assert!(
        wakes.load(std::sync::atomic::Ordering::SeqCst) > woken_on_arrival,
        "and be woken to do it"
    );
    hub.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_client_that_gives_up_the_wait_returns_at_once_and_withdraws_its_request() {
    // an agent cancels a call (or quits) while the window is still asking
    let dir = std::env::temp_dir().join(format!("scrigno-cli-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = crate::ipc::endpoint(&dir, "cli");
    let hub = Hub::with_timeout(Duration::from_secs(30));
    hub.set_unlocked(true);
    hub.start_at(socket.clone());
    let stop = Arc::new(AtomicBool::new(false));
    let (sock, flag) = (socket.clone(), stop.clone());
    let started = std::time::Instant::now();
    let client = std::thread::spawn(move || read_values(&sock, &[GITHUB.to_string()], "t", &flag).err().unwrap());
    let waiting = (0..200)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            hub.take_incoming().pop()
        })
        .expect("the request reaches the app");
    stop.store(true, Ordering::SeqCst);
    let failure = client.join().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "did not wait for the 30 second deadline"
    );
    assert!(failure.message.contains("cancelled"), "{}", failure.message);
    let withdrawn = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        waiting.is_gone()
    });
    assert!(withdrawn);
    hub.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
