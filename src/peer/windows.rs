//! Who is on the other end of a named pipe, read from the process APIs.
//!
//! The pipe tells which process connected (`GetNamedPipeClientProcessId`); everything else is looked up from that
//! process id. Windows has no session id in the Unix sense (a terminal that groups the processes started from it):
//! `session_id` is the logon session, which every program the user runs shares.
#![allow(
    unsafe_code,
    reason = "reads process and file information, which only the Windows API can give"
)]

use crate::ipc::Stream;
use crate::winuser::{own_user, process_user};
use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, HandleOrInvalid, HandleOrNull, OwnedHandle};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_BASIC_INFO, FILE_ID_INFO, FileBasicInfo, FileIdInfo, GetFileInformationByHandleEx,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

/// The process id of the client of a pipe this program serves.
fn client_pid(stream: &Stream) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: the pipe handle is open for as long as `stream` is borrowed; `pid` is a local.
    let ok = unsafe { GetNamedPipeClientProcessId(stream.as_raw_handle(), &mut pid) };
    (ok != 0 && pid != 0).then_some(pid)
}

/// The process on the other end of the pipe: its pid and program path.
pub fn peer_process(stream: &Stream) -> (i32, String) {
    match client_pid(stream) {
        Some(pid) => (pid as i32, program_path(pid as i32)),
        None => (0, String::new()),
    }
}

/// The peer runs as the same user as this process. The pipe's access list already keeps everyone else out; this checks
/// it again against the account the process really has, and a peer whose account cannot be read is refused.
pub fn is_same_user(stream: &Stream) -> bool {
    let Some(pid) = client_pid(stream) else { return false };
    matches!((process_user(pid), own_user()), (Some(them), Some(me)) if &them == me)
}

fn open_process(pid: u32) -> Option<OwnedHandle> {
    if pid == 0 {
        return None;
    }
    // SAFETY: an ordinary call; a null result (no such process, or no access) becomes `None`.
    let handle = unsafe { HandleOrNull::from_raw_handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)) };
    OwnedHandle::try_from(handle).ok()
}

/// The program file a process is running, or an empty string when it cannot be told.
pub fn program_path(pid: i32) -> String {
    let Some(process) = u32::try_from(pid).ok().and_then(open_process) else {
        return String::new();
    };
    // long paths are possible: 32 768 UTF-16 units is the most Windows allows
    let mut buf = vec![0u16; 32 * 1024];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` is valid for `len` units, and `len` is updated to the number written (without the NUL).
    let ok = unsafe { QueryFullProcessImageNameW(process.as_raw_handle(), 0, buf.as_mut_ptr(), &mut len) };
    if ok == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

/// When and whether a process started and ended: (creation time, has exited).
fn lifetime(process: &OwnedHandle) -> Option<(u64, bool)> {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the handle is open and the four outputs are locals.
    let ok = unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    let as_u64 = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    (ok != 0).then(|| (as_u64(created), as_u64(exited) != 0))
}

/// The process that started `pid`, when the system says so and it still is that process. Windows keeps the parent's id
/// after the parent exits, and may give the id to an unrelated program later: a parent that is gone, or that started
/// after its child, is not reported.
pub fn parent_of(pid: i32) -> Option<i32> {
    let pid = u32::try_from(pid).ok().filter(|p| *p != 0)?;
    // SAFETY: an ordinary call; an invalid result becomes `None`.
    let snapshot = unsafe { HandleOrInvalid::from_raw_handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)) };
    let snapshot = OwnedHandle::try_from(snapshot).ok()?;
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..PROCESSENTRY32W::default()
    };
    let mut parent = None;
    // SAFETY: `snapshot` is open and `entry` has its size set, as both calls require.
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) } != 0;
    while more {
        if entry.th32ProcessID == pid {
            parent = Some(entry.th32ParentProcessID);
            break;
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) } != 0;
    }
    // 0 is the idle process and 4 the system: the top of the tree, not a program to name
    let parent = parent.filter(|p| *p > 4)?;
    let (child_start, _) = lifetime(&open_process(pid)?)?;
    let (parent_start, parent_gone) = lifetime(&open_process(parent)?)?;
    (!parent_gone && parent_start <= child_start).then_some(parent as i32)
}

/// The Windows session (the logon, which every program the user starts shares) of a process, or -1.
///
/// There is no terminal here to tell one command prompt's programs from another's, so a standing approval for a
/// program covers that program wherever the user starts it in this session.
pub fn session_id(pid: i32) -> i32 {
    let Some(pid) = u32::try_from(pid).ok().filter(|p| *p != 0) else {
        return -1;
    };
    let mut session = 0u32;
    // SAFETY: `session` is a local that receives the answer.
    if unsafe { ProcessIdToSessionId(pid, &mut session) } == 0 {
        return -1;
    }
    i32::try_from(session).unwrap_or(-1)
}

/// The file to read to hash the program of a process: its path (the running image cannot be opened any other way).
pub(super) fn image_to_read(_pid: i32, path: &str) -> String {
    path.to_string()
}

/// Where the file is on the disk (volume and file id), its size, when it was written, changed and created. The change
/// time is the one a program cannot set back.
///
/// The file is only the running program if it has not been replaced since the process started (a running program can be
/// renamed away and another put at its path, which is then read here in its place). The change time says: a file that
/// changed after the process was created is not what that process runs, and goes unidentified, so that nothing is
/// remembered for it. `pid` is 0 when the process is not known (a file looked at for its own sake).
pub(super) fn file_key(pid: i32, file: &std::fs::File, meta: &std::fs::Metadata) -> Option<super::ExeKey> {
    let handle = file.as_raw_handle();
    let mut id = FILE_ID_INFO::default();
    let mut basic = FILE_BASIC_INFO::default();
    // SAFETY: the handle is open for the calls and each buffer is a local of exactly the size passed.
    let (ok_id, ok_basic) = unsafe {
        (
            GetFileInformationByHandleEx(
                handle,
                FileIdInfo,
                &mut id as *mut _ as *mut c_void,
                size_of::<FILE_ID_INFO>() as u32,
            ),
            GetFileInformationByHandleEx(
                handle,
                FileBasicInfo,
                &mut basic as *mut _ as *mut c_void,
                size_of::<FILE_BASIC_INFO>() as u32,
            ),
        )
    };
    if ok_id == 0 || ok_basic == 0 {
        return None;
    }
    if pid > 0 {
        let (started, _) = lifetime(&open_process(pid as u32)?)?;
        if basic.ChangeTime < 0 || basic.ChangeTime as u64 > started {
            return None;
        }
    }
    let word = |at: usize| u64::from_le_bytes(id.FileId.Identifier[at..at + 8].try_into().unwrap_or_default());
    Some([
        id.VolumeSerialNumber,
        word(0),
        word(8),
        meta.len(),
        basic.LastWriteTime as u64,
        basic.ChangeTime as u64,
        basic.CreationTime as u64,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipe_client_in_this_process_is_this_process_and_this_user() {
        let dir = std::env::temp_dir().join(format!("scrigno-peer-{}", std::process::id()));
        let path = crate::ipc::endpoint(&dir, "peer-test");
        let listener = crate::ipc::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let stream = listener.incoming().next().unwrap().unwrap();
            let (pid, program) = peer_process(&stream);
            (pid, program, is_same_user(&stream))
        });
        let client = crate::ipc::connect(&path).unwrap();
        let (pid, program, same) = server.join().unwrap();
        drop(client);
        assert_eq!(pid, std::process::id() as i32);
        assert_eq!(program, program_path(pid));
        assert!(same, "the account of this very process");
    }

    #[test]
    fn the_logon_session_of_this_process_is_known() {
        assert!(session_id(std::process::id() as i32) >= 0);
        assert_eq!(session_id(-5), -1);
    }

    /// A copy of a system program under `name`, started and left running for a few seconds.
    fn running_copy(name: &str) -> (std::process::Child, std::path::PathBuf) {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/running-image-test");
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join(name);
        let _ = std::fs::remove_file(&copy);
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        std::fs::copy(system.join("ping.exe"), &copy).unwrap();
        let child = std::process::Command::new(&copy)
            .args(["-n", "8", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        (child, copy)
    }

    #[test]
    fn a_program_replaced_while_it_runs_is_no_longer_identified() {
        let (mut child, path) = running_copy("replaced.exe");
        let pid = child.id() as i32;
        let text = path.to_str().unwrap();
        assert!(
            super::super::exe_hash(pid, text).is_some(),
            "the file the process started from is identified"
        );
        // a running program cannot be overwritten, but it can be renamed, and another file put in its place
        let aside = path.with_extension("old");
        let _ = std::fs::remove_file(&aside);
        std::fs::rename(&path, &aside).unwrap();
        std::fs::write(&path, b"not the program that is running").unwrap();
        assert_eq!(
            super::super::exe_hash(pid, text),
            None,
            "what is at the path now is not what the process runs"
        );
        // looking at the file for its own sake (no process) still works
        assert!(super::super::exe_hash(0, text).is_some());
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn a_parent_that_is_gone_or_never_was_is_not_reported() {
        assert_eq!(parent_of(0), None);
        assert_eq!(parent_of(-1), None);
        // a process id no one has
        assert_eq!(parent_of(0x7fff_fff0), None);
    }
}
