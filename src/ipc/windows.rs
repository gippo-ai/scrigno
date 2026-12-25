//! The Windows side of `ipc`: a named pipe that only the current user can open.
//!
//! A pipe has no timeouts of its own, so every read, write and accept is an overlapped operation that is waited for with a
//! deadline and cancelled when the deadline passes; that keeps `set_read_timeout` and `set_write_timeout` working the way
//! they do on a Unix socket. The listener always holds one waiting instance of the pipe, so a client never finds the
//! name missing between two connections.
#![allow(
    unsafe_code,
    reason = "named pipes and overlapped I/O are only reachable through the Windows API"
)]

use crate::winuser::{AccessList, own_user, process_user};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, HandleOrInvalid, HandleOrNull, OwnedHandle, RawHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
    ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile,
    SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};

/// Size of the pipe's buffers in each direction. The system treats it as a hint.
const BUFFER: u32 = 64 * 1024;
/// How many times `connect` waits for a busy pipe, and for how long each time.
const BUSY_TRIES: u32 = 5;
const BUSY_WAIT_MS: u32 = 500;

/// The path as the NUL-terminated UTF-16 string the Windows API wants.
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let name: Vec<u16> = path.as_os_str().encode_wide().collect();
    if name.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the pipe name holds a NUL"));
    }
    Ok(name.into_iter().chain(Some(0)).collect())
}

fn os_error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

/// One manual-reset event, released when dropped.
struct Event(OwnedHandle);

impl Event {
    fn new() -> io::Result<Event> {
        // SAFETY: no attributes and no name; a null result is turned into an error by `HandleOrNull`.
        let handle = unsafe { HandleOrNull::from_raw_handle(CreateEventW(null(), 1, 0, null())) };
        OwnedHandle::try_from(handle)
            .map(Event)
            .map_err(|_| io::Error::last_os_error())
    }
}

/// Run one overlapped operation on `handle` and wait up to `timeout_ms` for it, then cancel it. `start` issues the call
/// with the `OVERLAPPED` it is given and returns its result. An operation that is cancelled is still waited for, so
/// nothing the system holds a pointer to (the buffer, the `OVERLAPPED`) is gone before it lets go.
fn transfer(
    handle: &OwnedHandle,
    timeout_ms: u32,
    start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
) -> io::Result<u32> {
    let event = Event::new()?;
    let handle = handle.as_raw_handle() as HANDLE;
    let mut overlapped = OVERLAPPED {
        hEvent: event.0.as_raw_handle() as HANDLE,
        ..OVERLAPPED::default()
    };
    let mut timed_out = false;
    if start(handle, &mut overlapped) == 0 {
        let code = io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
        if code != ERROR_IO_PENDING {
            return Err(os_error(code));
        }
        // SAFETY: `event` is open for the call.
        if unsafe { WaitForSingleObject(event.0.as_raw_handle() as HANDLE, timeout_ms) } != WAIT_OBJECT_0 {
            timed_out = true;
            // SAFETY: `overlapped` belongs to the operation started above; if it has finished meanwhile this does nothing.
            unsafe { CancelIoEx(handle, &overlapped) };
        }
    }
    let mut done = 0u32;
    // SAFETY: `overlapped` is the one the operation used. Waiting here returns once it has finished or been cancelled.
    if unsafe { GetOverlappedResult(handle, &overlapped, &mut done, 1) } != 0 {
        return Ok(done);
    }
    let code = io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
    if timed_out && code == ERROR_OPERATION_ABORTED {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "the operation timed out"));
    }
    Err(os_error(code))
}

/// One end of a connection.
pub struct Stream {
    handle: Pipe,
    /// Milliseconds, or `INFINITE`.
    read_ms: AtomicU32,
    write_ms: AtomicU32,
}

fn millis(timeout: Option<Duration>) -> io::Result<u32> {
    match timeout {
        None => Ok(INFINITE),
        Some(d) if d.is_zero() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cannot set a zero duration timeout",
        )),
        Some(d) => Ok(d.as_millis().clamp(1, (INFINITE - 1) as u128) as u32),
    }
}

impl Stream {
    fn new(handle: Pipe) -> Stream {
        Stream {
            handle,
            read_ms: AtomicU32::new(INFINITE),
            write_ms: AtomicU32::new(INFINITE),
        }
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.read_ms.store(millis(timeout)?, Ordering::Relaxed);
        Ok(())
    }

    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.write_ms.store(millis(timeout)?, Ordering::Relaxed);
        Ok(())
    }
}

impl AsRawHandle for Stream {
    fn as_raw_handle(&self) -> RawHandle {
        self.handle.as_raw_handle()
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let (ptr, len) = (buf.as_mut_ptr(), buf.len().min(u32::MAX as usize) as u32);
        let timeout = self.read_ms.load(Ordering::Relaxed);
        match transfer(&self.handle, timeout, |h, ov| {
            // SAFETY: `buf` is borrowed for the whole call and `transfer` does not return before the read is over.
            unsafe { ReadFile(h, ptr, len, null_mut(), ov) }
        }) {
            Ok(n) => Ok(n as usize),
            // the other end closed: the end of the data, as on a socket
            Err(e) if matches!(e.raw_os_error(), Some(c) if c == ERROR_BROKEN_PIPE as i32 || c == ERROR_PIPE_NOT_CONNECTED as i32) => {
                Ok(0)
            }
            Err(e) => Err(e),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let (ptr, len) = (buf.as_ptr(), buf.len().min(u32::MAX as usize) as u32);
        let timeout = self.write_ms.load(Ordering::Relaxed);
        transfer(&self.handle, timeout, |h, ov| {
            // SAFETY: `buf` is borrowed for the whole call and `transfer` does not return before the write is over.
            unsafe { WriteFile(h, ptr, len, null_mut(), ov) }
        })
        .map(|n| n as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A named pipe that accepts connections.
pub struct Listener {
    name: Vec<u16>,
    owner: AccessList,
    /// The instance that is waiting for the next client.
    next: Mutex<Option<Pipe>>,
}

/// A pipe handle. One made by this program as a server counts toward the name it serves (see `instance`).
struct Pipe {
    handle: ManuallyDrop<OwnedHandle>,
    /// The name, for an instance this program serves; `None` for the client's end of a connection.
    served: Option<Vec<u16>>,
}

impl Deref for Pipe {
    type Target = OwnedHandle;
    fn deref(&self) -> &OwnedHandle {
        &self.handle
    }
}

/// How many instances of each pipe name this program holds right now.
fn held() -> &'static Mutex<HashMap<Vec<u16>, usize>> {
    static HELD: OnceLock<Mutex<HashMap<Vec<u16>, usize>>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

impl Drop for Pipe {
    fn drop(&mut self) {
        // closing and counting happen under one lock, so that `instance` never sees a count that is out of step with
        // the handles that are really open
        let mut held = held().lock().unwrap();
        // SAFETY: the handle is dropped here once and never used again.
        unsafe { ManuallyDrop::drop(&mut self.handle) };
        if let Some(name) = self.served.take()
            && let Some(count) = held.get_mut(&name)
        {
            *count -= 1;
            if *count == 0 {
                held.remove(&name);
            }
        }
    }
}

/// One instance of the pipe, as a server.
///
/// The first one is created with `FILE_FLAG_FIRST_PIPE_INSTANCE`, which fails when the name is already taken: that is how
/// a listener notices that another program got there first. When this program already holds an instance of the name,
/// that one has our access list, which keeps every other account from adding instances to the pipe, so adding one more
/// (the next waiting instance, or a listener started again while clients still hold the old connections) needs no such
/// check. The count is read and the instance made under one lock, so a name this program no longer holds is never
/// joined by mistake.
fn instance(name: &[u16], owner: &AccessList) -> io::Result<Pipe> {
    let mut held = held().lock().unwrap();
    let ours = held.get(name).is_some_and(|count| *count > 0);
    let open = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | if ours { 0 } else { FILE_FLAG_FIRST_PIPE_INSTANCE };
    let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    // SAFETY: `name` is NUL-terminated and `owner` lives through the call; an invalid result becomes an error below.
    let handle = unsafe {
        HandleOrInvalid::from_raw_handle(CreateNamedPipeW(
            name.as_ptr(),
            open,
            mode,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            owner.attributes(),
        ))
    };
    let handle = OwnedHandle::try_from(handle).map_err(|_| io::Error::last_os_error())?;
    *held.entry(name.to_vec()).or_default() += 1;
    Ok(Pipe {
        handle: ManuallyDrop::new(handle),
        served: Some(name.to_vec()),
    })
}

/// Start listening on the pipe `path` (`\\.\pipe\<name>`). Only the current user can connect, and not from another
/// machine. Fails when another process already listens on that name.
pub fn bind(path: &Path) -> io::Result<Listener> {
    let name = wide(path)?;
    let owner = AccessList::owner_only()?;
    let first = instance(&name, &owner)?;
    Ok(Listener {
        name,
        owner,
        next: Mutex::new(Some(first)),
    })
}

impl Listener {
    /// The connections as they arrive, for ever.
    pub fn incoming(&self) -> Incoming<'_> {
        Incoming(self)
    }

    fn accept(&self) -> io::Result<Stream> {
        let waiting = self.next.lock().unwrap().take();
        let pipe = match waiting {
            Some(p) => p,
            None => instance(&self.name, &self.owner)?,
        };
        let stream = Stream::new(pipe);
        // waits for a client, for as long as it takes (`close` is one that only wakes it)
        let connected = match transfer(&stream.handle, INFINITE, |h, ov| {
            // SAFETY: `h` is the open pipe instance and `ov` outlives the operation (see `transfer`).
            unsafe { ConnectNamedPipe(h, ov) }
        }) {
            Ok(_) => Ok(()),
            // the client got in before this call: connected all the same
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) => Ok(()),
            // typically a client that connected and left before this call (ERROR_NO_DATA)
            Err(e) => Err(e),
        };
        // keep an instance waiting before this one is handed over or dropped, so the name is never without one
        *self.next.lock().unwrap() = instance(&self.name, &self.owner).ok();
        connected.map(|()| stream)
    }
}

/// What `Listener::incoming` returns.
pub struct Incoming<'a>(&'a Listener);

impl Iterator for Incoming<'_> {
    type Item = io::Result<Stream>;

    fn next(&mut self) -> Option<Self::Item> {
        let accepted = self.0.accept();
        if accepted.is_err() {
            // whatever is wrong, do not turn the caller's loop into a busy one
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(accepted)
    }
}

/// Open a connection to the pipe `path`. Only a pipe served by a process of the same user is accepted: the namespace is
/// shared by every account on the machine, and the answer to a request for secrets must not be asked of a stranger.
pub fn connect(path: &Path) -> io::Result<Stream> {
    let name = wide(path)?;
    for _ in 0..BUSY_TRIES {
        // SAFETY: `name` is NUL-terminated; an invalid result becomes an error below. The impersonation level
        // "identification" lets the server learn who this is and nothing more.
        let handle = unsafe {
            HandleOrInvalid::from_raw_handle(CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                null_mut(),
            ))
        };
        match OwnedHandle::try_from(handle) {
            Ok(handle) => {
                let stream = Stream::new(Pipe {
                    handle: ManuallyDrop::new(handle),
                    served: None,
                });
                return if served_by_this_user(&stream) {
                    Ok(stream)
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "the pipe is not served by this user",
                    ))
                };
            }
            Err(_) => {
                let err = io::Error::last_os_error();
                if err.raw_os_error() != Some(ERROR_PIPE_BUSY as i32) {
                    return Err(err);
                }
                // every instance is in use for the moment: wait for one to free up
                // SAFETY: `name` is NUL-terminated.
                unsafe { WaitNamedPipeW(name.as_ptr(), BUSY_WAIT_MS) };
            }
        }
    }
    Err(io::Error::new(io::ErrorKind::TimedOut, "the pipe stayed busy"))
}

fn served_by_this_user(stream: &Stream) -> bool {
    let mut pid = 0u32;
    // SAFETY: the pipe handle is open for as long as `stream` is borrowed; `pid` is a local.
    if unsafe { GetNamedPipeServerProcessId(stream.as_raw_handle(), &mut pid) } == 0 {
        return false;
    }
    matches!((process_user(pid), own_user()), (Some(them), Some(me)) if &them == me)
}

/// Wake a listener out of `accept` (the caller has already told it to stop). The pipe goes away when the listener, once
/// awake, is dropped.
pub fn close(path: &Path) {
    let _ = connect(path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT,
    };
    use windows_sys::Win32::Security::{ACL, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};

    /// A security descriptor's access list in the text form, e.g. "D:P(A;;FA;;;LA)": the system writes well-known accounts
    /// by their short names ("LA" is the local administrator) and maps generic rights to specific ones ("GA" to "FA").
    fn access_list_text(descriptor: PSECURITY_DESCRIPTOR) -> String {
        let mut text: *mut u16 = null_mut();
        // SAFETY: `descriptor` is a valid descriptor and `text` receives a string released below.
        let ok = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                null_mut(),
            )
        };
        assert_ne!(ok, 0);
        // SAFETY: a NUL-terminated string the system allocated: read up to the NUL, then release it.
        unsafe {
            let mut len = 0;
            while *text.add(len) != 0 {
                len += 1;
            }
            let list = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            list
        }
    }

    /// The access list of a live pipe instance.
    fn access_list_of(pipe: &OwnedHandle) -> String {
        let mut dacl: *mut ACL = null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: the handle is open and the outputs are locals; the descriptor is released below.
        let code = unsafe {
            GetSecurityInfo(
                pipe.as_raw_handle(),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &mut dacl,
                null_mut(),
                &mut descriptor,
            )
        };
        assert_eq!(code, 0, "GetSecurityInfo failed");
        let list = access_list_text(descriptor);
        // SAFETY: `descriptor` was allocated by `GetSecurityInfo` and is released once.
        unsafe { LocalFree(descriptor) };
        list
    }

    /// Who a rule is for: what follows the last ";;;", without the closing bracket.
    fn trustee(list: &str) -> &str {
        list.rsplit_once(";;;").map_or("", |(_, t)| t.trim_end_matches(')'))
    }

    #[test]
    fn the_pipe_is_open_to_its_owner_and_to_no_one_else() {
        let dir = std::env::temp_dir().join(format!("scrigno-acl-{}", std::process::id()));
        let path = crate::ipc::endpoint(&dir, "acl");
        let listener = bind(&path).unwrap();
        let waiting = listener.next.lock().unwrap().take().unwrap();
        let live = access_list_of(&waiting);
        // the same account, written the way the system writes it: the access list this program asked for, read back
        let asked = access_list_text(listener.owner.descriptor());
        assert!(live.starts_with("D:P"), "protected from inherited rules: {live}");
        assert_eq!(live.matches("(A;").count(), 1, "one rule and no more: {live}");
        assert!(!live.contains("(D;"), "no deny rules to reason about: {live}");
        assert_eq!(trustee(&live), trustee(&asked), "live {live}, asked {asked}");
        assert!(!trustee(&live).is_empty());
        // and it is not "everyone" (WD), "authenticated users" (AU), "users" (BU) or the like
        for wide_open in ["WD", "AU", "BU", "IU", "NU"] {
            assert_ne!(trustee(&live), wide_open, "{live}");
        }
    }

    #[test]
    fn an_instance_is_added_to_a_name_this_program_holds_and_only_to_one_it_holds() {
        let dir = std::env::temp_dir().join(format!("scrigno-held-{}", std::process::id()));
        let path = crate::ipc::endpoint(&dir, "held");
        let first = bind(&path).unwrap();
        // a clients' connection outlives its listener: the name stays held, so listening again works at once
        let client = crate::ipc::connect(&path).unwrap();
        let stream = first.incoming().next().unwrap().unwrap();
        drop(first);
        let again = bind(&path).expect("the name is still ours while a connection is open");
        drop(again);
        drop(stream);
        drop(client);
        // nothing held now: the name is free to take again, and taking it needs no help from the count
        assert!(held().lock().unwrap().get(&wide(&path).unwrap()).is_none());
        drop(bind(&path).unwrap());
    }
}
