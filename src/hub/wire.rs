//! The messages on a local connection, whatever they say: each a 4-byte big-endian length followed by JSON, over an
//! endpoint that only its owner can open; and the reasons a request can fail.

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// The largest message accepted either way.
pub const MAX_MESSAGE: usize = 64 * 1024;

/// Why a request failed. The strings are part of the protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// Scrigno is locked.
    Locked,
    /// Command-line access is switched off in the settings.
    Disabled,
    /// A reference named nothing the command line may see, or is ambiguous.
    NotFound,
    /// The person said no (or a recent no still applies).
    Denied,
    /// Nobody answered in time.
    Timeout,
    /// Too many requests are waiting.
    Busy,
    /// The request itself is malformed.
    BadRequest,
    /// The program asking is not the one this endpoint is for.
    Stranger,
}

impl Code {
    /// The code a reply names, when it is one this version knows.
    pub fn from_name(name: &str) -> Option<Code> {
        [
            Code::Locked,
            Code::Disabled,
            Code::NotFound,
            Code::Denied,
            Code::Timeout,
            Code::Busy,
            Code::BadRequest,
            Code::Stranger,
        ]
        .into_iter()
        .find(|c| c.as_str() == name)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Code::Locked => "locked",
            Code::Disabled => "disabled",
            Code::NotFound => "not_found",
            Code::Denied => "denied",
            Code::Timeout => "timeout",
            Code::Busy => "busy",
            Code::BadRequest => "bad_request",
            Code::Stranger => "stranger",
        }
    }

    /// The process exit status for this failure (0 is success, 1 is a plain error, 2 is bad usage).
    pub fn exit_status(self) -> i32 {
        match self {
            Code::BadRequest => 2,
            Code::Locked | Code::Disabled => 3,
            Code::Denied | Code::Timeout | Code::Busy | Code::Stranger => 4,
            Code::NotFound => 5,
        }
    }
}

/// Write one message.
pub fn write_message<T: Serialize>(w: &mut impl Write, msg: &T) -> std::io::Result<()> {
    // the bytes may hold secrets: wiped when this function returns
    let body = zeroize::Zeroizing::new(serde_json::to_vec(msg).map_err(std::io::Error::other)?);
    if body.len() > MAX_MESSAGE {
        return Err(std::io::Error::other(t!(
            "message too large",
            "messaggio troppo grande"
        )));
    }
    w.write_all(&(body.len() as u32).to_be_bytes())?;
    w.write_all(&body)?;
    w.flush()
}

/// Read one message, refusing anything over the size limit before allocating for it.
pub fn read_message<T: for<'de> Deserialize<'de>>(r: &mut impl Read) -> std::io::Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let n = u32::from_be_bytes(len) as usize;
    if n == 0 || n > MAX_MESSAGE {
        return Err(std::io::Error::other(t!(
            "invalid message length",
            "lunghezza del messaggio non valida"
        )));
    }
    let mut body = zeroize::Zeroizing::new(vec![0u8; n]);
    r.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(std::io::Error::other)
}

/// A reader its owner can give up on: it waits in the short steps of the stream's own read timeout, and stops with an
/// error once `stop` is set or `deadline` passes. Dropping the stream then tells the app that nobody waits any more.
pub struct Cancellable<'a, R> {
    pub inner: R,
    pub stop: &'a AtomicBool,
    pub deadline: Instant,
}

impl<R: Read> Read for Cancellable<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
        loop {
            if self.stop.load(Ordering::SeqCst) {
                return Err(std::io::Error::other(t!("cancelled", "annullata")));
            }
            if Instant::now() >= self.deadline {
                return Err(TimedOut.into());
            }
            match self.inner.read(buf) {
                Err(e) if matches!(e.kind(), WouldBlock | TimedOut | Interrupted) => continue,
                other => return other,
            }
        }
    }
}
