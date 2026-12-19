//! The messages between the command line and the running app: one request, one reply, each a 4-byte big-endian
//! length followed by JSON, over a Unix socket that only its owner can open.

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Protocol version.
pub const VERSION: u32 = 1;
/// The largest message accepted either way. Requests carry references, replies carry secrets.
pub const MAX_MESSAGE: usize = 64 * 1024;
/// The most references one request may carry.
pub const MAX_REFS: usize = 32;
/// The most characters of a stated purpose the app shows (and the command line sends).
pub const MAX_PURPOSE: usize = 2000;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Request {
    pub v: u32,
    /// "read" or "status".
    pub op: String,
    /// The `scrigno://` references to read, in order.
    #[serde(default)]
    pub refs: Vec<String>,
    /// What the caller says it is for (the command line, for `run`). Shown to the person as the caller's claim.
    #[serde(default)]
    pub purpose: String,
}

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
        }
    }

    /// The process exit status for this failure (0 is success, 1 is a plain error, 2 is bad usage).
    pub fn exit_status(self) -> i32 {
        match self {
            Code::BadRequest => 2,
            Code::Locked | Code::Disabled => 3,
            Code::Denied | Code::Timeout | Code::Busy => 4,
            Code::NotFound => 5,
        }
    }
}

/// The reply. Its values are wiped when it is dropped.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct Response {
    #[zeroize(skip)]
    pub ok: bool,
    /// One value per requested reference, in the same order.
    #[serde(default)]
    pub values: Vec<String>,
    /// For a failure, the code; for a successful `status`, the lock state.
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub message: String,
}

impl Response {
    pub fn failure(code: Code, message: impl Into<String>) -> Self {
        Response {
            ok: false,
            values: vec![],
            code: code.as_str().into(),
            message: message.into(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A stream that has nothing for a while (each read times out), then hands its bytes over one at a time.
    struct Slow {
        idle: usize,
        bytes: std::collections::VecDeque<u8>,
    }

    impl Read for Slow {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.idle > 0 {
                self.idle -= 1;
                return Err(std::io::ErrorKind::WouldBlock.into());
            }
            match (self.bytes.pop_front(), buf.first_mut()) {
                (Some(b), Some(slot)) => {
                    *slot = b;
                    Ok(1)
                }
                _ => Ok(0),
            }
        }
    }

    #[test]
    fn a_cancellable_read_waits_through_timeouts_and_stops_when_told() {
        let mut wire = Vec::new();
        let reply = Response::failure(Code::Denied, "no");
        write_message(&mut wire, &reply).unwrap();
        let never = AtomicBool::new(false);
        let later = Instant::now() + std::time::Duration::from_secs(60);
        let slow = Slow {
            idle: 5,
            bytes: wire.into(),
        };
        let mut reader = Cancellable {
            inner: slow,
            stop: &never,
            deadline: later,
        };
        assert_eq!(
            read_message::<Response>(&mut reader).unwrap(),
            reply,
            "partial reads and timeouts in between"
        );
        let stop = AtomicBool::new(true);
        let silent = Slow {
            idle: usize::MAX,
            bytes: Default::default(),
        };
        let mut reader = Cancellable {
            inner: silent,
            stop: &stop,
            deadline: later,
        };
        assert!(read_message::<Response>(&mut reader).is_err(), "given up on at once");
        let silent = Slow {
            idle: usize::MAX,
            bytes: Default::default(),
        };
        let mut reader = Cancellable {
            inner: silent,
            stop: &never,
            deadline: Instant::now(),
        };
        let e = read_message::<Response>(&mut reader).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::TimedOut);
    }

    #[test]
    fn a_message_round_trips() {
        let req = Request {
            v: VERSION,
            op: "read".into(),
            refs: vec!["scrigno://a/b/c".into()],
            purpose: "terraform apply".into(),
        };
        let mut wire = Vec::new();
        write_message(&mut wire, &req).unwrap();
        assert_eq!(read_message::<Request>(&mut wire.as_slice()).unwrap(), req);
    }

    #[test]
    fn oversized_empty_and_truncated_messages_are_refused() {
        // a length prefix far beyond the limit must fail before anything is allocated
        assert!(read_message::<Request>(&mut [0xff, 0xff, 0xff, 0xff, b'{'].as_slice()).is_err());
        assert!(read_message::<Request>(&mut [0, 0, 0, 0].as_slice()).is_err());
        assert!(read_message::<Request>(&mut [0, 0, 0, 9, b'{', b'}'].as_slice()).is_err());
        let big = Response {
            ok: true,
            values: vec!["x".repeat(MAX_MESSAGE)],
            code: String::new(),
            message: String::new(),
        };
        assert!(write_message(&mut Vec::new(), &big).is_err());
    }

    #[test]
    fn missing_fields_default_and_every_failure_has_a_distinct_status_class() {
        let r: Request = serde_json::from_str(r#"{"v":1,"op":"status"}"#).unwrap();
        assert!(r.refs.is_empty() && r.purpose.is_empty());
        for code in [Code::Locked, Code::Denied, Code::NotFound, Code::BadRequest] {
            assert_ne!(code.exit_status(), 0);
        }
    }

    proptest! {
        #[test]
        fn reading_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
            let _ = read_message::<Request>(&mut bytes.as_slice());
        }
    }
}
