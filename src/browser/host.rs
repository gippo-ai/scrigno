//! The local program a browser starts for the extension: `scrigno chrome-extension://<identifier>/`.
//!
//! It reads one message from its input, passes it to the running app, writes the answer to its output and ends. Browsers
//! put a 4-byte length before each message, in the machine's byte order. It decides nothing: the app does.

use super::protocol::{Request, Response};
use super::{EXTENSIONS, endpoint};
use crate::hub::client::{Trouble, exchange};
use crate::hub::wire::{Code, MAX_MESSAGE};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use zeroize::Zeroizing;

const SCHEME: &str = "chrome-extension://";

/// Whether a browser started this process, for whichever extension.
pub fn is_start(args: &[String]) -> bool {
    args.get(1).is_some_and(|a| a.starts_with(SCHEME))
}

/// Run as the local program and return the process exit status.
pub fn main(args: &[String]) -> i32 {
    let known = EXTENSIONS
        .iter()
        .any(|id| args.get(1).is_some_and(|a| *a == format!("{SCHEME}{id}/")));
    if !known {
        // browsers check this too, against the file that names this program
        eprintln!("scrigno: unknown extension");
        return 2;
    }
    serve(std::io::stdin(), std::io::stdout(), &endpoint())
}

fn no(code: &str) -> Response {
    let mut r = Response::default();
    r.code = code.into();
    r
}

fn read(input: &mut impl Read) -> std::io::Result<Request> {
    let mut len = [0u8; 4];
    input.read_exact(&mut len)?;
    let n = u32::from_ne_bytes(len) as usize;
    if n == 0 || n > MAX_MESSAGE {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0u8; n];
    input.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(std::io::Error::other)
}

fn write(output: &mut impl Write, answer: &Response) -> std::io::Result<()> {
    let body = Zeroizing::new(serde_json::to_vec(answer).map_err(std::io::Error::other)?);
    output.write_all(&(body.len() as u32).to_ne_bytes())?;
    output.write_all(&body)?;
    output.flush()
}

fn serve(mut input: impl Read + Send + 'static, mut output: impl Write, endpoint: &Path) -> i32 {
    let answer = match read(&mut input) {
        Err(_) => no(Code::BadRequest.as_str()),
        Ok(question) => {
            // the browser closes the input when nobody waits for the answer any more: hanging up tells the app
            let gone = Arc::new(AtomicBool::new(false));
            let seen = gone.clone();
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut input, &mut std::io::sink());
                seen.store(true, Ordering::SeqCst);
            });
            match exchange(endpoint, &question, &gone) {
                Ok(answer) => answer,
                Err(Trouble::Receiving(e)) if e.kind() == std::io::ErrorKind::TimedOut => no(Code::Timeout.as_str()),
                Err(_) => no("unreachable"),
            }
        }
    };
    i32::from(write(&mut output, &answer).is_err())
}

/// A message from the browser, for the fuzzers.
#[cfg(fuzzing)]
pub fn fuzz_message(data: &[u8]) {
    use super::protocol::Browser;
    use crate::hub::Service;
    if let Ok(q) = read(&mut &data[..]) {
        let _ = Browser::check(q, true, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framed(body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32).to_ne_bytes()[..], body].concat()
    }

    fn answer_to(input: Vec<u8>) -> Response {
        let nowhere = crate::ipc::endpoint(&std::env::temp_dir().join("scrigno-no-such-app"), "browser");
        let mut out = Vec::new();
        assert_eq!(serve(std::io::Cursor::new(input), &mut out, &nowhere), 0);
        let n = u32::from_ne_bytes(out[..4].try_into().unwrap()) as usize;
        assert_eq!(out.len(), n + 4);
        serde_json::from_slice(&out[4..]).unwrap()
    }

    #[test]
    fn a_browsers_start_is_told_from_the_command_line() {
        let args = |a: &str| vec!["scrigno".to_string(), a.to_string()];
        assert!(is_start(&args("chrome-extension://abc/")));
        assert!(!is_start(&args("read")) && !is_start(&["scrigno".into()]));
        assert_eq!(main(&args("chrome-extension://abcdefghijklmnopabcdefghijklmnop/")), 2);
    }

    #[test]
    fn what_cannot_be_asked_is_answered_with_the_reason() {
        for bad in [
            vec![],
            framed(b""),
            framed(b"not json"),
            framed(br#"{"v":1}"#),
            vec![0xff; 8],
            u32::MAX.to_ne_bytes().to_vec(),
        ] {
            assert_eq!(answer_to(bad).code, "bad_request");
        }
        let good = br#"{"v":1,"origin":"https://github.com","want":["password"]}"#;
        assert_eq!(answer_to(framed(good)).code, "unreachable", "the app is not running");
    }

    mod hostile_input {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn reading_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
                let _ = read(&mut bytes.as_slice());
                let _ = read(&mut framed(&bytes).as_slice());
            }
        }
    }
}
