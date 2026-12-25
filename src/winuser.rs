//! Windows accounts: which user a process runs as, and the access lists that say who may use what Scrigno makes.
//!
//! The named pipes of the SSH agent and the command line (`ipc`) are in a namespace every user of the machine shares,
//! so each one is created with an explicit access list, and each peer is checked against the user it claims to be. The
//! process itself has a list too, which keeps the user's other programs out of its memory (`hardening`).
#![allow(
    unsafe_code,
    reason = "calls the Windows security APIs, which only take raw pointers"
)]

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, HandleOrNull, OwnedHandle};
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// A security identifier: the stable name of a user (or group) inside Windows. Held as words so that it is aligned the
/// way the system's own structure is.
#[derive(Clone, PartialEq, Eq)]
pub struct Sid {
    words: Vec<u32>,
    len: usize,
}

impl Sid {
    /// Copy the SID `sid` points at, or `None` when it is not a valid one.
    ///
    /// # Safety
    /// `sid` must be null or point at a SID that stays readable for the length the system reports for it.
    unsafe fn copy_of(sid: PSID) -> Option<Sid> {
        // SAFETY: the caller promises `sid` is readable; `IsValidSid` checks that it is well formed before its length is used.
        unsafe {
            if sid.is_null() || IsValidSid(sid) == 0 {
                return None;
            }
            let len = GetLengthSid(sid) as usize;
            let mut words = vec![0u32; len.div_ceil(4)];
            std::ptr::copy_nonoverlapping(sid as *const u8, words.as_mut_ptr() as *mut u8, len);
            Some(Sid { words, len })
        }
    }

    /// The text form, "S-1-5-21-...", which the access list below is written in.
    pub(crate) fn text(&self) -> Option<String> {
        let mut out: *mut u16 = null_mut();
        // SAFETY: `self.words` holds a valid SID (checked when it was copied) and is aligned for one.
        if unsafe { ConvertSidToStringSidW(self.words.as_ptr() as PSID, &mut out) } == 0 || out.is_null() {
            return None;
        }
        // SAFETY: on success `out` is a NUL-terminated string the system allocated: read up to the NUL, then release it.
        unsafe {
            let mut len = 0;
            while *out.add(len) != 0 {
                len += 1;
            }
            let text = String::from_utf16(std::slice::from_raw_parts(out, len)).ok();
            LocalFree(out as *mut c_void);
            text
        }
    }
}

/// The user a process runs as, or `None` when it cannot be told (the process is gone, or this user may not look).
pub fn process_user(pid: u32) -> Option<Sid> {
    if pid == 0 {
        return None;
    }
    // SAFETY: an ordinary call; a null result (no such process or no access) is turned into `None` by `HandleOrNull`.
    let process = unsafe {
        OwnedHandle::try_from(HandleOrNull::from_raw_handle(OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )))
    }
    .ok()?;
    let mut token: HANDLE = null_mut();
    // SAFETY: `process` is open for the call and `token` is a local that receives the new handle.
    if unsafe { OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    // SAFETY: the call succeeded, so `token` is a handle this code now owns.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut needed = 0u32;
    // SAFETY: a zero-length buffer is the documented way to ask how big the answer is; `needed` is a local.
    unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut needed) };
    if needed == 0 || needed > 4096 {
        return None;
    }
    // words of 8 bytes: a `TOKEN_USER` holds a pointer and wants that alignment
    let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buf` is valid for `needed` bytes and `needed` is a local.
    let ok = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buf.as_mut_ptr() as *mut c_void,
            needed,
            &mut needed,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: the call filled `buf` with a `TOKEN_USER` whose SID points inside `buf`, which is alive here.
    unsafe { Sid::copy_of((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid) }
}

/// The user this process runs as.
pub fn own_user() -> Option<&'static Sid> {
    static OWN: OnceLock<Option<Sid>> = OnceLock::new();
    // SAFETY: `GetCurrentProcessId` has no arguments and cannot fail.
    OWN.get_or_init(|| process_user(unsafe { GetCurrentProcessId() }))
        .as_ref()
}

/// This user's SID as text, or an error to pass on.
fn own_sid() -> io::Result<String> {
    own_user()
        .and_then(Sid::text)
        .ok_or_else(|| io::Error::other("cannot tell which user this is"))
}

/// An access list and the security attributes that carry it.
pub struct AccessList {
    descriptor: PSECURITY_DESCRIPTOR,
    attributes: SECURITY_ATTRIBUTES,
}

// SAFETY: the descriptor is a block of memory owned here and never changed after it is made.
unsafe impl Send for AccessList {}
// SAFETY: as above: shared references only read it.
unsafe impl Sync for AccessList {}

/// What the user's other programs may do with a Scrigno process: end it, wait for it, and ask which program it is and
/// whose (`PROCESS_TERMINATE`, `SYNCHRONIZE`, `PROCESS_QUERY_LIMITED_INFORMATION`). Not read or write its memory, copy
/// its handles, start threads in it or attach a debugger.
const PROCESS_RIGHTS: u32 = 0x0010_1001;
/// `PROCESS_ALL_ACCESS`.
const ALL_PROCESS_RIGHTS: u32 = 0x001f_ffff;

impl AccessList {
    /// Gives an object to the current user alone: no other account, administrators included, is let in by the list (an
    /// administrator can still take ownership, as always on Windows).
    pub fn owner_only() -> io::Result<AccessList> {
        // a protected list (no inherited rules) with one rule: this user, every right
        Self::from_sddl(&format!("D:P(A;;GA;;;{})", own_sid()?))
    }

    /// For this process: the user's other programs get `PROCESS_RIGHTS`, the system itself everything. The owner of an
    /// object can always rewrite its list unless a rule for "owner rights" (`OW`) says otherwise, so there is one.
    pub fn own_process() -> io::Result<AccessList> {
        let sid = own_sid()?;
        Self::from_sddl(&format!(
            "D:P(A;;{PROCESS_RIGHTS:#x};;;{sid})(A;;{PROCESS_RIGHTS:#x};;;OW)(A;;{ALL_PROCESS_RIGHTS:#x};;;SY)"
        ))
    }

    fn from_sddl(sddl: &str) -> io::Result<AccessList> {
        let sddl: Vec<u16> = sddl.encode_utf16().chain(Some(0)).collect();
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: `sddl` is NUL-terminated and outlives the call; `descriptor` receives a block that `Drop` releases.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(AccessList {
            descriptor,
            attributes: SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            },
        })
    }

    /// The descriptor itself.
    pub fn descriptor(&self) -> PSECURITY_DESCRIPTOR {
        self.descriptor
    }

    /// For the `lpSecurityAttributes` argument of the call that creates the object. Valid while `self` is.
    pub fn attributes(&self) -> *const SECURITY_ATTRIBUTES {
        &self.attributes
    }
}

impl Drop for AccessList {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by the system for this value and is released once.
        unsafe { LocalFree(self.descriptor) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_runs_as_a_user_with_a_readable_name() {
        let me = own_user().expect("a user");
        let text = me.text().unwrap();
        assert!(text.starts_with("S-1-5-"), "{text}");
        // the same answer by pid, and no answer for a process that does not exist
        assert!(process_user(std::process::id()) == Some(me.clone()));
        assert!(process_user(0).is_none());
        assert!(process_user(u32::MAX - 3).is_none());
    }

    #[test]
    fn the_access_list_is_made_and_released() {
        for list in [AccessList::owner_only().unwrap(), AccessList::own_process().unwrap()] {
            assert!(!list.attributes().is_null());
        }
    }
}
