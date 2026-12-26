//! Asking the running app: one request over its socket, and the reply, with a wait that can be given up.

use crate::cli::protocol::{Code, MAX_PURPOSE, Request, Response, VERSION};
use crate::hub::client::{Trouble, exchange};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use zeroize::Zeroizing;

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

/// Send one request and read the reply. Setting `stop` gives up the wait and hangs up, which withdraws the request.
pub(in crate::cli) fn request(socket: &Path, req: &Request, stop: &AtomicBool) -> Result<Response, Failure> {
    exchange(socket, req, stop).map_err(|trouble| match trouble {
        Trouble::NotThere => fail(
            3,
            t!(
                "Scrigno is not running, or the command line is turned off (Settings → SSH / CLI)",
                "Scrigno non è in esecuzione, oppure la riga di comando è disattivata (Impostazioni → SSH / CLI)"
            ),
        ),
        Trouble::Sending(e) => fail(1, tf!("sending failed: {e}", "invio non riuscito: {e}")),
        Trouble::Receiving(e) => fail(
            1,
            tf!(
                "no valid answer from Scrigno: {e}",
                "nessuna risposta valida da Scrigno: {e}"
            ),
        ),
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
