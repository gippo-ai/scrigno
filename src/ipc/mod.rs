//! The local transport of the SSH agent and the command line: a Unix socket in the data directory, or a named pipe on
//! Windows. Both ends only ever talk to the same user's processes, and the code that serves a connection is the same
//! on every platform.
//!
//! `bind` returns a listener and `connect` a `Stream`; they behave like their `std::os::unix::net` namesakes
//! (`incoming`, `set_read_timeout`, `set_write_timeout`, `Read` and `Write`). `bind` makes the endpoint reachable by
//! its owner alone, and `close` wakes a listener that waits in `accept` and removes the endpoint.

use std::path::{Path, PathBuf};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{Stream, bind, close, connect};
#[cfg(windows)]
pub use windows::{Stream, bind, close, connect};

/// Where the endpoint called `name` ("agent", "cli") lives for the data directory `dir`: a socket file there on
/// Unix, a pipe whose name is derived from `dir` on Windows (the pipe namespace is shared by every user of the
/// machine, so the name must differ between users and between data directories).
pub fn endpoint(dir: &Path, name: &str) -> PathBuf {
    imp_endpoint(dir, name)
}

#[cfg(unix)]
fn imp_endpoint(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.sock"))
}

#[cfg(windows)]
fn imp_endpoint(dir: &Path, name: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    // Windows paths are not case sensitive, so two spellings of one directory are one directory
    let digest = Sha256::digest(dir.to_string_lossy().to_lowercase().as_bytes());
    let id: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    PathBuf::from(format!(r"\\.\pipe\scrigno-{name}-{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_endpoint_depends_on_the_data_directory_and_the_name() {
        let a = endpoint(Path::new("one"), "agent");
        assert_eq!(a, endpoint(Path::new("one"), "agent"));
        assert_ne!(a, endpoint(Path::new("two"), "agent"));
        assert_ne!(a, endpoint(Path::new("one"), "cli"));
    }

    /// One request and one reply over a real endpoint, then the endpoint is gone.
    #[test]
    fn a_message_goes_there_and_back_and_close_stops_the_listener() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("scrigno-ipc-{}", std::process::id()));
        let path = endpoint(&dir, "echo");
        let listener = bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let mut served = 0;
            for conn in listener.incoming() {
                // the connection that close() makes to wake the loop says nothing, and on Windows it may already be
                // gone when the accept completes ("the pipe is being closed"): either way the loop is over
                let Ok(mut stream) = conn else { break };
                let mut buf = [0u8; 5];
                if stream.read_exact(&mut buf).is_err() {
                    break;
                }
                stream.write_all(&buf).unwrap();
                served += 1;
            }
            served
        });
        let mut client = connect(&path).unwrap();
        client.write_all(b"hello").unwrap();
        let mut back = [0u8; 5];
        client.read_exact(&mut back).unwrap();
        assert_eq!(&back, b"hello");
        drop(client);
        close(&path);
        assert_eq!(server.join().unwrap(), 1);
        assert!(connect(&path).is_err(), "nothing listens any more");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_silent_peer_times_out_instead_of_blocking_for_ever() {
        use std::io::Read;
        use std::time::{Duration, Instant};
        let dir = std::env::temp_dir().join(format!("scrigno-ipc-t-{}", std::process::id()));
        let path = endpoint(&dir, "quiet");
        let listener = bind(&path).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            // accept and say nothing until told to go
            let conn = listener.incoming().next().unwrap().unwrap();
            let _ = rx.recv();
            drop(conn);
        });
        let mut client = connect(&path).unwrap();
        client.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let started = Instant::now();
        let err = client.read(&mut [0u8; 1]).unwrap_err();
        assert!(
            matches!(
                err.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ),
            "{err:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        tx.send(()).unwrap();
        server.join().unwrap();
        close(&path);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
