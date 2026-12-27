//! Who is on the other end of a Unix socket, read from the kernel (`SO_PEERCRED`, `LOCAL_PEERPID`, `/proc`, libproc).
#![allow(
    unsafe_code,
    reason = "reads the peer's credentials from the socket, which only libc can do"
)]

use crate::ipc::Stream;

/// The process on the other end of the socket: its pid and program path.
#[cfg(target_os = "macos")]
pub fn peer_process(stream: &Stream) -> (i32, String) {
    use std::os::fd::AsRawFd;
    let fd = stream.as_raw_fd();
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    // SOL_LOCAL = 0, LOCAL_PEERPID = 2
    // SAFETY: `fd` is open for as long as `stream` is borrowed; the output pointer and `len` describe `pid`.
    let rc = unsafe { libc::getsockopt(fd, 0, 2, &mut pid as *mut _ as *mut libc::c_void, &mut len) };
    if rc != 0 || pid <= 0 {
        return (0, String::new());
    }
    (pid, program_path(pid))
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn peer_process(stream: &Stream) -> (i32, String) {
    use std::os::fd::AsRawFd;
    // SAFETY: `ucred` is a plain C struct of integers, for which all-zero bytes are a valid value.
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the descriptor is open for as long as `stream` is borrowed; the output pointer and `len` describe `cred`.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    if rc != 0 {
        return (0, String::new());
    }
    (cred.pid, program_path(cred.pid))
}

/// The user id of the process on the other end of the socket.
#[cfg(target_os = "macos")]
pub fn peer_uid(stream: &Stream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
    // SAFETY: the descriptor is open for as long as `stream` is borrowed; both outputs are locals.
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    (rc == 0).then_some(uid)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn peer_uid(stream: &Stream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    // SAFETY: `ucred` is a plain C struct of integers, for which all-zero bytes are a valid value.
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the descriptor is open for as long as `stream` is borrowed; the output pointer and `len` describe `cred`.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    (rc == 0).then_some(cred.uid)
}

/// The peer runs as the same user as this process. The socket files are `0600`, but they are created before they
/// are restricted, and this closes that gap: anyone else who connects is dropped.
pub fn is_same_user(stream: &Stream) -> bool {
    // SAFETY: `geteuid` has no arguments and cannot fail.
    peer_uid(stream) == Some(unsafe { libc::geteuid() })
}

/// The program file a process is running, or an empty string when it cannot be told.
#[cfg(target_os = "macos")]
pub fn program_path(pid: i32) -> String {
    if pid <= 0 {
        return String::new();
    }
    let mut buf = vec![0u8; 4096];
    // SAFETY: `buf` is valid for writes of `buf.len()` bytes, which is the size passed.
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr() as *mut libc::c_void, buf.len() as u32) };
    if n > 0 {
        String::from_utf8_lossy(&buf[..n as usize]).into_owned()
    } else {
        String::new()
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn program_path(pid: i32) -> String {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The process that started `pid`, when the system says so.
#[cfg(target_os = "macos")]
pub fn parent_of(pid: i32) -> Option<i32> {
    process_info(pid).map(|info| info.pbi_ppid as i32)
}

/// When `pid` started, in seconds and microseconds.
#[cfg(target_os = "macos")]
pub(super) fn started(pid: i32) -> Option<(i64, i64)> {
    process_info(pid).map(|info| (info.pbi_start_tvsec as i64, info.pbi_start_tvusec as i64))
}

#[cfg(target_os = "macos")]
fn process_info(pid: i32) -> Option<libc::proc_bsdinfo> {
    // SAFETY: `proc_bsdinfo` is a plain C struct of integers and byte arrays, valid when zeroed.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: the buffer is `info`, `size` bytes long, and is only written by the call.
    let n = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size,
        )
    };
    (n == size).then_some(info)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn parent_of(pid: i32) -> Option<i32> {
    // "pid (name) S ppid ...": the name may hold spaces and parentheses, so split after the last ")"
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// The session (terminal) id of a process, or -1 when it cannot be read.
pub fn session_id(pid: i32) -> i32 {
    if pid <= 0 {
        return -1;
    }
    // SAFETY: `getsid` takes the pid by value and touches no memory of ours.
    unsafe { libc::getsid(pid) }
}

/// The file to read to hash the program of `pid`. On Linux that is the running image itself (`/proc/<pid>/exe`), even
/// if its file was replaced or deleted; elsewhere the path.
pub(super) fn image_to_read(pid: i32, path: &str) -> String {
    if cfg!(target_os = "linux") && pid > 0 {
        format!("/proc/{pid}/exe")
    } else {
        path.to_string()
    }
}

/// device, inode, size, modification time, and change time.
pub(super) fn file_key(_pid: i32, _file: &std::fs::File, meta: &std::fs::Metadata) -> Option<super::ExeKey> {
    use std::os::unix::fs::MetadataExt;
    Some([
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime() as u64,
        meta.mtime_nsec() as u64,
        meta.ctime() as u64,
        meta.ctime_nsec() as u64,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parent_is_the_one_the_kernel_reports() {
        let me = std::process::id() as i32;
        assert_eq!(parent_of(me), Some(std::os::unix::process::parent_id() as i32));
    }

    #[test]
    fn a_connection_from_this_user_is_recognised() {
        let (a, b) = Stream::pair().unwrap();
        assert!(is_same_user(&a) && is_same_user(&b));
        // SAFETY: `geteuid` has no arguments and cannot fail.
        assert_eq!(peer_uid(&a), Some(unsafe { libc::geteuid() }));
    }

    #[test]
    fn the_peer_of_a_socket_pair_is_this_process() {
        let (a, _b) = Stream::pair().unwrap();
        let (pid, path) = peer_process(&a);
        assert_eq!(pid, std::process::id() as i32);
        assert_eq!(
            std::path::Path::new(&path).file_name(),
            std::env::current_exe().unwrap().file_name()
        );
    }
}
