//! Process hardening, applied first thing in `main`: keep the decrypted vault out of core dumps and
//! out of reach of other processes' debuggers.
//!
//! Best effort: each step can fail (or be refused by the system) without stopping the app. This raises
//! the bar for another process running as the same user; it does not stop root or the kernel.
//! Windows has no equivalent step yet.

/// Apply every hardening step this platform supports.
pub fn apply() {
    #[cfg(unix)]
    unix::apply();
}

#[cfg(unix)]
mod unix {
    #![allow(unsafe_code, reason = "process-wide limits and flags that only libc can set")]

    pub(super) fn apply() {
        disable_core_dumps();
        deny_debugger_attach();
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

    /// Other processes of the same user must not be able to attach a debugger and read memory.
    #[cfg(target_os = "linux")]
    fn deny_debugger_attach() {
        // SAFETY: PR_SET_DUMPABLE takes plain integers. A non-dumpable process cannot be ptrace-attached by
        // non-root peers and its /proc/<pid>/mem is closed to them.
        unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) };
    }

    /// Release builds only: a debug build would otherwise refuse the developer's own debugger.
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
