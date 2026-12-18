//! The Unix socket side of `ipc`: the standard library's own types, with an owner-only socket file.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};

/// Start listening at `path`, replacing a stale socket file, and make the file `0600`. The directory is created
/// when missing.
pub fn bind(path: &Path) -> io::Result<Listener> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::remove_file(path);
    let listener = Listener::bind(path)?;
    // the file exists for a moment before this: whoever else connects in between is dropped by `peer::is_same_user`
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(listener)
}

/// Open a connection to the listener at `path`.
pub fn connect(path: &Path) -> io::Result<Stream> {
    Stream::connect(path)
}

/// Wake the listener at `path` out of `accept` (the caller has already told it to stop), then remove the socket file.
pub fn close(path: &Path) {
    let _ = Stream::connect(path);
    let _ = std::fs::remove_file(path);
}
