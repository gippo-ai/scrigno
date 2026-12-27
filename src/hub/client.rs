//! The other end of a hub's endpoint: one question to the running app, and its answer, with a wait that can be given up.

use super::wire::{Cancellable, read_message, write_message};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// How long to wait for the app: a little more than the app waits for the person.
const WAIT: Duration = Duration::from_secs(75);

/// Why there is no answer.
#[derive(Debug)]
pub enum Trouble {
    /// Nothing listens there.
    NotThere,
    Sending(std::io::Error),
    Receiving(std::io::Error),
}

/// A reader that closes this process to others as soon as the first bytes of the answer are there. `read_message` reads
/// the length before the body, so the process is closed before any secret is in its memory.
struct CloseOnAnswer<R>(R);

impl<R: Read> Read for CloseOnAnswer<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(buf)?;
        crate::hardening::close_to_others();
        Ok(n)
    }
}

/// Closes this process to others when a request ends, however it ends. One that failed must not leave `scrigno mcp` open:
/// another of its calls may hold a secret.
struct CloseAtTheEnd;

impl Drop for CloseAtTheEnd {
    fn drop(&mut self) {
        crate::hardening::close_to_others();
    }
}

/// Send one request and read the reply. Setting `stop` gives up the wait and hangs up, which withdraws the request.
pub fn exchange<Q: Serialize, A: DeserializeOwned>(
    endpoint: &Path,
    question: &Q,
    stop: &AtomicBool,
) -> Result<A, Trouble> {
    let _closed_after = CloseAtTheEnd;
    crate::hardening::open_to_identification();
    let mut stream = crate::ipc::connect(endpoint).map_err(|_| Trouble::NotThere)?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    write_message(&mut stream, question).map_err(Trouble::Sending)?;
    let deadline = Instant::now() + WAIT;
    read_message(&mut CloseOnAnswer(Cancellable {
        inner: &mut stream,
        stop,
        deadline,
    }))
    .map_err(Trouble::Receiving)
}
