//! Asking the running app: one request over its socket, and the reply, with a wait that can be given up.

use crate::cli::protocol::{Cancellable, Code, MAX_PURPOSE, Request, Response, VERSION, read_message, write_message};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// How long to wait for the app: a little more than the app waits for the person.
const WAIT: Duration = Duration::from_secs(75);

/// Why a command failed: the message for the person and the exit status.
#[derive(Debug)]
pub struct Failure {
    pub status: i32,
    pub message: String,
}

pub(super) fn fail(status: i32, message: impl Into<String>) -> Failure {
    Failure {
        status,
        message: message.into(),
    }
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

/// Send one request and read the reply. Setting `stop` gives up the wait and hangs up, which withdraws the request.
pub(in crate::cli) fn request(socket: &Path, req: &Request, stop: &AtomicBool) -> Result<Response, Failure> {
    crate::hardening::open_to_identification();
    let mut stream = crate::ipc::connect(socket).map_err(|_| {
        fail(
            3,
            t!(
                "Scrigno is not running, or the command line is turned off (Settings → SSH / CLI)",
                "Scrigno non è in esecuzione, oppure la riga di comando è disattivata (Impostazioni → SSH / CLI)"
            ),
        )
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    write_message(&mut stream, req).map_err(|e| fail(1, tf!("sending failed: {e}", "invio non riuscito: {e}")))?;
    let deadline = Instant::now() + WAIT;
    read_message(&mut CloseOnAnswer(Cancellable {
        inner: &mut stream,
        stop,
        deadline,
    }))
    .map_err(|e| {
        fail(
            1,
            tf!(
                "no valid answer from Scrigno: {e}",
                "nessuna risposta valida da Scrigno: {e}"
            ),
        )
    })
}

/// Read the secrets named by `refs`, in order. All or nothing.
/// The purpose is what the person approves, and a standing approval is tied to it: one too long to show whole is
/// refused here rather than cut, so the window never shows part of a command as if it were all of it.
pub(in crate::cli) fn read_values(
    socket: &Path,
    refs: &[String],
    purpose: &str,
    stop: &AtomicBool,
) -> Result<Vec<Zeroizing<String>>, Failure> {
    if purpose.chars().count() > MAX_PURPOSE {
        return Err(fail(
            2,
            tf!(
                "the command is too long to show in the approval window (over {MAX_PURPOSE} characters): put it in a script file and run that",
                "il comando è troppo lungo da mostrare nella finestra di approvazione (oltre {MAX_PURPOSE} caratteri): mettilo in un file di script ed esegui quello"
            ),
        ));
    }
    let req = Request {
        v: VERSION,
        op: "read".into(),
        refs: refs.to_vec(),
        purpose: purpose.to_string(),
    };
    let reply = request(socket, &req, stop)?;
    if !reply.ok {
        let status = Code::from_name(&reply.code).map_or(1, Code::exit_status);
        return Err(fail(status, reply.message.clone()));
    }
    if reply.values.len() != refs.len() {
        return Err(fail(
            1,
            t!("inconsistent answer from Scrigno", "risposta di Scrigno incoerente"),
        ));
    }
    Ok(reply.values.iter().map(|v| Zeroizing::new(v.clone())).collect())
}
