//! Process hardening, applied first thing in `main`: keep the decrypted vault out of core dumps and
//! out of reach of other processes' debuggers.
//!
//! Best effort: each step can fail (or be refused by the system) without stopping the app. This raises
//! the bar for another process running as the same user; it does not stop root, an administrator or the kernel, nor
//! the program that started this one, which on Windows was handed full access to it at that moment.

/// Apply every hardening step this platform supports. A `command` (`scrigno read`, `run`, `mcp`) is not yet closed to
/// other processes on Linux: see `open_to_identification`.
pub fn apply(command: bool) {
    #[cfg(unix)]
    unix::apply(command);
    #[cfg(windows)]
    {
        let _ = command;
        windows::apply();
    }
}

/// Let the app see which program this is, before asking it for something. On Linux the flag that keeps debuggers away
/// also hides `/proc/<pid>/exe` from the user's other processes, the app included, which would then take its own command
/// for a stranger. So a command asks while it is open, holding no secret, and calls `close_to_others` when the answer
/// starts to arrive, or when there will be none. `scrigno mcp` opens again for its next request; if a command it started
/// is still running then, that command's environment holds the same secrets and is as readable. Closing keeps later
/// programs out; it does not throw out a debugger attached before, nor close a file already open on this memory. Does
/// nothing in the app, which is always closed.
pub fn open_to_identification() {
    #[cfg(target_os = "linux")]
    unix::open_to_identification();
}

/// The answer is arriving: from here on this process may hold secrets.
pub fn close_to_others() {
    #[cfg(target_os = "linux")]
    unix::set_dumpable(false);
}

#[cfg(unix)]
mod unix {
    #![allow(unsafe_code, reason = "process-wide limits and flags that only libc can set")]

    /// The app itself, which is closed from its start and never opens.
    #[cfg(target_os = "linux")]
    static ALWAYS_CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub(super) fn apply(command: bool) {
        disable_core_dumps();
        #[cfg(target_os = "linux")]
        if !command {
            ALWAYS_CLOSED.store(true, std::sync::atomic::Ordering::SeqCst);
            set_dumpable(false);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = command;
            deny_debugger_attach();
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn open_to_identification() {
        if !ALWAYS_CLOSED.load(std::sync::atomic::Ordering::SeqCst) {
            set_dumpable(true);
        }
    }

    /// A crash must not write the decrypted vault into a core file.
    pub(super) fn disable_core_dumps() {
        let none = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: plain syscall with a valid pointer to a local.
        unsafe { libc::setrlimit(libc::RLIMIT_CORE, &none) };
    }

    /// Off: other processes of the same user cannot attach a debugger, read memory, or see which program this is.
    #[cfg(target_os = "linux")]
    pub(super) fn set_dumpable(on: bool) {
        // SAFETY: PR_SET_DUMPABLE takes plain integers. A non-dumpable process cannot be ptrace-attached by
        // non-root peers and its /proc/<pid>/mem is closed to them.
        unsafe { libc::prctl(libc::PR_SET_DUMPABLE, libc::c_ulong::from(on), 0, 0, 0) };
    }

    /// Other processes of the same user must not be able to attach a debugger and read memory. Release builds only: a
    /// debug build would otherwise refuse the developer's own debugger.
    #[cfg(all(target_os = "macos", not(debug_assertions)))]
    fn deny_debugger_attach() {
        // SAFETY: PT_DENY_ATTACH ignores its other arguments.
        unsafe { libc::ptrace(libc::PT_DENY_ATTACH, 0, std::ptr::null_mut(), 0) };
    }

    #[cfg(not(any(target_os = "linux", all(target_os = "macos", not(debug_assertions)))))]
    fn deny_debugger_attach() {}

    #[cfg(test)]
    mod tests {
        #[test]
        fn core_dumps_are_disabled() {
            super::disable_core_dumps();
            let mut lim = libc::rlimit {
                rlim_cur: 1,
                rlim_max: 1,
            };
            // SAFETY: valid pointer to a local.
            assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut lim) }, 0);
            assert_eq!(lim.rlim_cur, 0);
            assert_eq!(lim.rlim_max, 0);
        }
    }
}

#[cfg(windows)]
mod windows {
    #![allow(
        unsafe_code,
        reason = "calls the Windows process and security APIs, which only take raw handles"
    )]

    use crate::winuser::AccessList;
    use std::io;
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, SetKernelObjectSecurity,
    };
    use windows_sys::Win32::System::ErrorReporting::{WER_FAULT_REPORTING_FLAG_NOHEAP, WerSetFlags};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    pub(super) fn apply() {
        keep_heap_out_of_crash_reports();
        let _ = close_to_other_programs();
    }

    /// A crash report must not carry the decrypted vault. Full dumps that an administrator turned on for the whole
    /// machine are taken by the system and are not affected.
    fn keep_heap_out_of_crash_reports() {
        // SAFETY: takes a plain flag and changes only this process's reports.
        unsafe { WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP) };
    }

    /// The user's other programs must not be able to open this process to read its memory or attach a debugger.
    pub(super) fn close_to_other_programs() -> io::Result<()> {
        let list = AccessList::own_process()?;
        // SAFETY: the handle stands for this process and is always valid; the descriptor lives until the end of the call.
        let ok = unsafe {
            SetKernelObjectSecurity(
                GetCurrentProcess(),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                list.descriptor(),
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, HandleOrNull, OwnedHandle};
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::Security::{
            AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, TOKEN_ADJUST_PRIVILEGES,
            TOKEN_PRIVILEGES,
        };
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_CREATE_THREAD, PROCESS_DUP_HANDLE,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, PROCESS_VM_READ, PROCESS_VM_WRITE,
        };

        /// `WRITE_DAC`: the right to replace the access list, which an owner has unless told otherwise.
        const WRITE_DAC: u32 = 0x0004_0000;

        fn opens(rights: u32) -> bool {
            // SAFETY: an ordinary call; a null result means the system refused.
            let handle = unsafe { HandleOrNull::from_raw_handle(OpenProcess(rights, 0, std::process::id())) };
            OwnedHandle::try_from(handle).is_ok()
        }

        /// An elevated program may hold the right to debug anything, which no access list stops: give it up, so that
        /// what is tested is the list (CI runs as an administrator).
        fn drop_debug_privilege() {
            let name: Vec<u16> = "SeDebugPrivilege\0".encode_utf16().collect();
            let mut token = null_mut();
            // SAFETY: the out arguments are locals, `name` ends with a NUL, and the token is closed by its owner.
            unsafe {
                assert_ne!(
                    OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token),
                    0
                );
                let token = OwnedHandle::from_raw_handle(token);
                let mut off = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    Privileges: [LUID_AND_ATTRIBUTES::default()],
                };
                assert_ne!(
                    LookupPrivilegeValueW(null(), name.as_ptr(), &mut off.Privileges[0].Luid),
                    0
                );
                AdjustTokenPrivileges(token.as_raw_handle(), 0, &off, 0, null_mut(), null_mut());
            }
        }

        #[test]
        fn other_programs_of_the_user_cannot_open_the_process_to_read_it() {
            drop_debug_privilege();
            assert!(
                opens(PROCESS_VM_READ),
                "open to begin with, or this test proves nothing"
            );
            super::close_to_other_programs().unwrap();
            for rights in [
                PROCESS_VM_READ,
                PROCESS_VM_WRITE,
                PROCESS_DUP_HANDLE,
                PROCESS_CREATE_THREAD,
                WRITE_DAC,
            ] {
                assert!(!opens(rights), "{rights:#x}");
            }
            // the agent and the command line look each other up, and the task manager can still end the program
            assert!(opens(PROCESS_QUERY_LIMITED_INFORMATION));
            assert!(opens(PROCESS_TERMINATE));
            assert!(crate::winuser::process_user(std::process::id()).is_some());
        }
    }
}
