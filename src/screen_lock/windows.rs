//! Windows: what Remote Desktop Services knows about this session (it runs the local sessions too).
#![allow(unsafe_code, reason = "calls the Windows session API, which only takes raw pointers")]

use std::ffi::c_void;
use std::ptr::null_mut;
use windows_sys::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK, WTSActive,
    WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};

pub(super) struct Session;

impl Session {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn is_locked(&mut self) -> Option<bool> {
        let mut info: *mut u16 = null_mut();
        let mut len = 0u32;
        // SAFETY: both out arguments are locals; on success `info` is a block that is released below.
        let ok = unsafe {
            WTSQuerySessionInformationW(
                WTS_CURRENT_SERVER_HANDLE,
                WTS_CURRENT_SESSION,
                WTSSessionInfoEx,
                &mut info,
                &mut len,
            )
        };
        if ok == 0 || info.is_null() {
            return None;
        }
        // SAFETY: the block holds a `WTSINFOEXW` when it is long enough for one; it is copied out, whatever its alignment.
        let answer = (len as usize >= size_of::<WTSINFOEXW>())
            .then(|| unsafe { std::ptr::read_unaligned(info as *const WTSINFOEXW) });
        // SAFETY: allocated by the call above and released once.
        unsafe { WTSFreeMemory(info as *mut c_void) };
        let answer = answer.filter(|a| a.Level == 1)?;
        // SAFETY: level 1 (checked above) says that this member of the union is the one filled in.
        let session = unsafe { answer.Data.WTSInfoExLevel1 };
        reading(session.SessionState == WTSActive, session.SessionFlags as u32)
    }
}

/// `active` is false when the session is on no screen: another user's is, or a remote desktop was disconnected.
fn reading(active: bool, flags: u32) -> Option<bool> {
    match flags {
        _ if !active => Some(true),
        WTS_SESSIONSTATE_LOCK => Some(true),
        WTS_SESSIONSTATE_UNLOCK => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_or_absent_session_is_locked_and_an_unknown_state_is_not_an_answer() {
        assert_eq!(reading(true, WTS_SESSIONSTATE_LOCK), Some(true));
        assert_eq!(reading(true, WTS_SESSIONSTATE_UNLOCK), Some(false));
        assert_eq!(reading(false, WTS_SESSIONSTATE_UNLOCK), Some(true));
        assert_eq!(reading(true, u32::MAX), None);
    }
}
