//! The messages between the command line and the running app: one request, one reply, each a 4-byte big-endian
//! length followed by JSON, over a Unix socket that only its owner can open.

pub use crate::hub::wire::Code;
#[cfg(any(test, fuzzing))]
pub use crate::hub::wire::{Cancellable, read_message, write_message};
use serde::{Deserialize, Serialize};

/// Protocol version.
pub const VERSION: u32 = 1;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::wire::MAX_MESSAGE;
    use proptest::prelude::*;
    use std::io::Read;
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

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
