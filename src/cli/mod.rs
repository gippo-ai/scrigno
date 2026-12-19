//! Command-line access to secrets, for scripts and AI agents.
//!
//! `scrigno read <ref>` prints one secret, `scrigno run -- <command>` starts a command with secrets in its
//! environment, and `scrigno mcp` lets an AI agent do the same while seeing only concealed output. All of them talk
//! to the running, unlocked app over a local socket; the app asks the person before handing anything over. See docs/THREAT_MODEL.md for what that protects and what it does not.
//!
//! `reference` parses `scrigno://vault/item/field`, `resolve` decides what the command line may see and reads it,
//! `protocol` is the wire format.
//!
//! The socket (`hub`) and the commands (`client`) run over `crate::ipc`: a Unix socket, or a named pipe on Windows.

pub mod broker;
pub mod client;
pub mod hub;
pub mod mcp;
pub mod protocol;
pub mod reference;
pub mod resolve;
#[cfg(test)]
mod tests;

/// Where the running app listens for the command line: `cli.sock` in the data directory, or a named pipe on Windows.
pub fn socket_path() -> std::path::PathBuf {
    crate::ipc::endpoint(&crate::vault::data_dir(), "cli")
}

/// Whether the command line asks for one of the CLI commands (and not for the window).
pub fn is_command(args: &[String]) -> bool {
    matches!(
        args.get(1).map(String::as_str),
        Some("read" | "run" | "status" | "mcp" | "help" | "--help" | "-h" | "--version" | "-V")
    )
}

/// Run a CLI command and return the process exit status. `args` includes the program name.
pub fn main(args: &[String]) -> i32 {
    client::main(&args[1..])
}
