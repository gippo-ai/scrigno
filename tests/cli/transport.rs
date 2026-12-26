//! The stand-in app's end of the connection, written without the program's own code so that it checks the real binary
//! against the protocol, not against itself: a Unix socket in the data directory, or a named pipe on Windows.

#[cfg(unix)]
pub use std::os::unix::net::UnixStream as Conn;

/// Listens for the command's connections, one after the other.
#[cfg(unix)]
pub struct Listener(std::os::unix::net::UnixListener);

#[cfg(unix)]
impl Listener {
    /// Start listening on `endpoint` for a command whose data directory is `dir`.
    pub fn bind(dir: &std::path::Path, endpoint: &str) -> Listener {
        Listener(std::os::unix::net::UnixListener::bind(dir.join(format!("{endpoint}.sock"))).unwrap())
    }

    pub fn incoming(&self) -> impl Iterator<Item = std::io::Result<Conn>> + '_ {
        self.0.incoming()
    }
}

#[cfg(windows)]
pub use pipe::Listener;

#[cfg(windows)]
mod pipe {
    use sha2::{Digest, Sha256};
    use std::io::{self, Read, Write};
    use std::os::windows::io::{AsRawHandle, HandleOrInvalid, OwnedHandle};
    use std::path::Path;
    use std::ptr::null_mut;
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{ERROR_BROKEN_PIPE, ERROR_PIPE_CONNECTED};
    use windows_sys::Win32::Storage::FileSystem::{FlushFileBuffers, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };

    /// One client, served with plain blocking calls.
    pub struct Conn(OwnedHandle);

    impl Read for Conn {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut done = 0u32;
            // SAFETY: the handle is open and `buf` is valid for the length passed; the call finishes before it returns.
            let ok = unsafe {
                ReadFile(
                    self.0.as_raw_handle(),
                    buf.as_mut_ptr(),
                    buf.len().min(u32::MAX as usize) as u32,
                    &mut done,
                    null_mut(),
                )
            };
            if ok != 0 {
                return Ok(done as usize);
            }
            let err = io::Error::last_os_error();
            // the client went away: the end of its data
            if err.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
                return Ok(0);
            }
            Err(err)
        }
    }

    impl Write for Conn {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut done = 0u32;
            // SAFETY: the handle is open and `buf` is valid for the length passed; the call finishes before it returns.
            let ok = unsafe {
                WriteFile(
                    self.0.as_raw_handle(),
                    buf.as_ptr(),
                    buf.len().min(u32::MAX as usize) as u32,
                    &mut done,
                    null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(done as usize)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Drop for Conn {
        fn drop(&mut self) {
            // SAFETY: the handle is open. This returns once the client has read everything that was written, so that
            // closing the pipe cannot cut a reply short.
            unsafe { FlushFileBuffers(self.0.as_raw_handle()) };
        }
    }

    pub struct Listener {
        name: Vec<u16>,
        next: Mutex<Option<OwnedHandle>>,
    }

    fn instance(name: &[u16]) -> io::Result<OwnedHandle> {
        // SAFETY: `name` is NUL-terminated; an invalid result becomes an error below.
        let handle = unsafe {
            HandleOrInvalid::from_raw_handle(CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                std::ptr::null(),
            ))
        };
        OwnedHandle::try_from(handle).map_err(|_| io::Error::last_os_error())
    }

    impl Listener {
        /// Start listening on `endpoint` for a command whose data directory is `dir`. The pipe's name is what the
        /// command works out from the directory: "scrigno-", the endpoint, "-" and the first 8 bytes of the SHA-256 of its lower-cased path, in hex.
        pub fn bind(dir: &Path, endpoint: &str) -> Listener {
            let digest = Sha256::digest(dir.to_string_lossy().to_lowercase().as_bytes());
            let id: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
            let name: Vec<u16> = format!(r"\\.\pipe\scrigno-{endpoint}-{id}")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            // made now, so the command can connect as soon as this returns
            let first = instance(&name).unwrap();
            Listener {
                name,
                next: Mutex::new(Some(first)),
            }
        }

        pub fn incoming(&self) -> impl Iterator<Item = io::Result<Conn>> + '_ {
            std::iter::repeat_with(move || {
                let pipe = match self.next.lock().unwrap().take() {
                    Some(p) => p,
                    None => instance(&self.name)?,
                };
                // SAFETY: the handle is an open pipe instance and the call blocks until a client has connected.
                let connected = unsafe { ConnectNamedPipe(pipe.as_raw_handle(), null_mut()) };
                let err = io::Error::last_os_error();
                if connected == 0 && err.raw_os_error() != Some(ERROR_PIPE_CONNECTED as i32) {
                    return Err(err);
                }
                *self.next.lock().unwrap() = instance(&self.name).ok();
                Ok(Conn(pipe))
            })
        }
    }
}
