//! Command-line access to secrets, for scripts and AI agents.
//!
//! `scrigno read <ref>` prints one secret and `scrigno run -- <command>` starts a command with secrets in its
//! environment. Both talk to the running, unlocked app over a local socket; the app asks the person before
//! handing anything over. See docs/THREAT_MODEL.md for what that protects and what it does not.
//!
//! `reference` parses `scrigno://vault/item/field`, `resolve` decides what the command line may see and reads it,
//! `protocol` is the wire format.
//!
//! The socket (`hub`) and the commands (`client`) are Unix-only. Elsewhere the types stay so the window is the same,
//! and `scrigno` says the command line is unavailable.
#![cfg_attr(
    not(unix),
    allow(
        dead_code,
        reason = "the socket and the commands that use most of this are Unix-only"
    )
)]

pub mod broker;
#[cfg(unix)]
pub mod client;
pub mod hub;
pub mod protocol;
pub mod reference;
pub mod resolve;
#[cfg(all(test, unix))]
mod tests;

/// Where the running app listens for the command line.
pub fn socket_path() -> std::path::PathBuf {
    crate::vault::data_dir().join("cli.sock")
}

/// Whether the command line asks for one of the CLI commands (and not for the window).
pub fn is_command(args: &[String]) -> bool {
    matches!(
        args.get(1).map(String::as_str),
        Some("read" | "run" | "status" | "help" | "--help" | "-h" | "--version" | "-V")
    )
}

/// Run a CLI command and return the process exit status. `args` includes the program name.
#[cfg(unix)]
pub fn main(args: &[String]) -> i32 {
    client::main(&args[1..])
}

#[cfg(not(unix))]
pub fn main(_args: &[String]) -> i32 {
    eprintln!(
        "scrigno: {}",
        t!(
            "the command line is not available on Windows yet.",
            "la riga di comando non è ancora disponibile su Windows."
        )
    );
    1
}
