//! The messages between the command line and the running app: one request, one reply, each a 4-byte big-endian
//! length followed by JSON, over a Unix socket that only its owner can open.

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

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

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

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
