//! Who is on the other end of the socket.
#![allow(
    unsafe_code,
    reason = "reads the peer's credentials from the socket, which only libc can do"
)]

/// The process on the other end of the socket: its pid and program path.
#[cfg(target_os = "macos")]
pub fn peer_process(stream: &std::os::unix::net::UnixStream) -> (i32, String) {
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
pub fn peer_process(stream: &std::os::unix::net::UnixStream) -> (i32, String) {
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
pub fn peer_uid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
    // SAFETY: the descriptor is open for as long as `stream` is borrowed; both outputs are locals.
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    (rc == 0).then_some(uid)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn peer_uid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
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
pub fn is_same_user(stream: &std::os::unix::net::UnixStream) -> bool {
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
    (n == size).then_some(info.pbi_ppid as i32)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn parent_of(pid: i32) -> Option<i32> {
    // "pid (name) S ppid ...": the name may hold spaces and parentheses, so split after the last ")"
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// The processes that led to `pid`, nearest first, as (pid, program path): its parent, that one's parent, and so on
/// up to `max` steps or the top of the tree.
pub fn ancestors(pid: i32, max: usize) -> Vec<(i32, String)> {
    let mut chain: Vec<(i32, String)> = Vec::new();
    let mut at = pid;
    while chain.len() < max {
        let Some(parent) = parent_of(at) else { break };
        if parent <= 1 || parent == at || chain.iter().any(|(p, _)| *p == parent) {
            break;
        }
        chain.push((parent, program_path(parent)));
        at = parent;
    }
    chain
}

/// The session (terminal) id of a process, or -1 when it cannot be read.
pub fn session_id(pid: i32) -> i32 {
    if pid <= 0 {
        return -1;
    }
    // SAFETY: `getsid` takes the pid by value and touches no memory of ours.
    unsafe { libc::getsid(pid) }
}

/// The largest program that is hashed. Anything bigger is not an ordinary executable, and goes unidentified.
const EXE_MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// device, inode, size, modification time, and change time. The change time is the one a program cannot set back: a user
/// can restore a modification time after overwriting a file, but not the time the file's inode last changed.
type ExeKey = (u64, u64, u64, i64, i64, i64, i64);

/// SHA-256 of the program the peer is running, so an approval covers that program and not whatever is later
/// put at the same path. On Linux the running image itself is read (`/proc/<pid>/exe`), even if its file was
/// replaced or deleted; on macOS the path is all there is. `None` when it cannot be read, in which case no
/// standing approval applies and the person is asked every time.
///
/// Hashing a large application takes a moment, so results are remembered per file (device, inode, size, modification and
/// change time): a changed file is hashed again, even if its modification time was put back.
pub fn exe_hash(pid: i32, path: &str) -> Option<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use std::collections::HashMap;
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<ExeKey, [u8; 32]>>> = OnceLock::new();

    let target = if cfg!(target_os = "linux") && pid > 0 {
        format!("/proc/{pid}/exe")
    } else {
        path.to_string()
    };
    if target.is_empty() {
        return None;
    }
    let mut file = std::fs::File::open(&target).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > EXE_MAX_BYTES {
        return None;
    }
    let key: ExeKey = (
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    );
    let cache = CACHE.get_or_init(Default::default);
    if let Some(h) = cache.lock().ok()?.get(&key) {
        return Some(*h);
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let hash: [u8; 32] = hasher.finalize().into();
    let mut cache = cache.lock().ok()?;
    if cache.len() >= 64 {
        cache.clear();
    }
    cache.insert(key, hash);
    Some(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn the_hash_is_the_programs_sha256_and_follows_changes() {
        let me = std::env::current_exe().unwrap();
        let path = me.to_string_lossy().into_owned();
        let expected: [u8; 32] = Sha256::digest(std::fs::read(&me).unwrap()).into();
        assert_eq!(exe_hash(std::process::id() as i32, &path), Some(expected));
        // a second look is served from the cache, with the same answer
        assert_eq!(exe_hash(std::process::id() as i32, &path), Some(expected));

        // a different program at another path hashes differently, and an edited file is hashed again
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/exe-hash-test");
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("program");
        std::fs::write(&copy, b"first").unwrap();
        let first = exe_hash(0, copy.to_str().unwrap()).unwrap();
        std::fs::write(&copy, b"second, longer").unwrap();
        let second = exe_hash(0, copy.to_str().unwrap()).unwrap();
        assert_ne!(first, second);
        assert_eq!(second, <[u8; 32]>::from(Sha256::digest(b"second, longer")));
    }

    #[test]
    fn the_process_tree_is_read_from_the_kernel() {
        let me = std::process::id() as i32;
        assert_eq!(parent_of(me), Some(std::os::unix::process::parent_id() as i32));
        let here = program_path(me);
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            std::path::Path::new(&here).file_name(),
            exe.file_name(),
            "own program: {here}"
        );
        let chain = ancestors(me, 8);
        assert!(!chain.is_empty() && chain.len() <= 8);
        assert_eq!(chain[0].0, std::os::unix::process::parent_id() as i32);
        assert!(chain.iter().all(|(p, _)| *p > 1), "stops before init");
        assert_eq!(ancestors(me, 0), vec![]);
        assert_eq!(parent_of(0), None);
    }

    #[test]
    fn a_connection_from_this_user_is_recognised() {
        let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
        assert!(is_same_user(&a) && is_same_user(&b));
        // SAFETY: `geteuid` has no arguments and cannot fail.
        assert_eq!(peer_uid(&a), Some(unsafe { libc::geteuid() }));
    }

    #[test]
    fn a_file_overwritten_with_its_old_modification_time_restored_is_hashed_again() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/exe-hash-test");
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("approved-program");
        let path = program.to_str().unwrap();
        let original = b"the approved program";
        let replacement = b"THE APPROVED PROGRAM";
        assert_eq!(original.len(), replacement.len());
        std::fs::write(&program, original).unwrap();
        let approved = exe_hash(0, path).unwrap();
        let mtime = std::fs::metadata(&program).unwrap().modified().unwrap();

        // someone with write access replaces it with something of the same size and puts the modification time back
        std::fs::write(&program, replacement).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&program)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        assert_eq!(
            std::fs::metadata(&program).unwrap().modified().unwrap(),
            mtime,
            "the mtime really was restored"
        );
        assert_ne!(
            exe_hash(0, path).unwrap(),
            approved,
            "same size and same mtime must not reuse the old hash"
        );
    }

    #[test]
    fn unreadable_or_odd_targets_are_unidentified() {
        assert_eq!(exe_hash(0, ""), None);
        assert_eq!(exe_hash(0, "/definitely/not/here"), None);
        assert_eq!(exe_hash(0, "/tmp"), None, "a directory is not a program");
    }
}
