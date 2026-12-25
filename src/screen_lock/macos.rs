//! macOS: the dictionary the window server keeps about this login session.
#![allow(
    unsafe_code,
    reason = "the dictionary comes without the types of its keys and values"
)]

use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;

/// There while the screen is locked, gone otherwise. Apple has never documented this key, so its absence is all that
/// an unlocked screen and a system that dropped it have in common; the idle timer covers the second.
const SCREEN_IS_LOCKED: &str = "CGSSessionScreenIsLocked";
/// False while another user's session is on the screen (fast user switching).
const ON_CONSOLE: &str = "kCGSSessionOnConsoleKey";

pub(super) struct Session;

impl Session {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn is_locked(&mut self) -> Option<bool> {
        let session = CGSessionCopyCurrentDictionary()?;
        let locked = flag(&session, SCREEN_IS_LOCKED).unwrap_or(false);
        let away = flag(&session, ON_CONSOLE) == Some(false);
        Some(locked || away)
    }
}

/// A yes or no in the dictionary, which the system writes as a boolean or as a number.
fn flag(session: &CFRetained<CFDictionary>, key: &str) -> Option<bool> {
    // SAFETY: the window server's dictionary has strings for keys, and its values are CF objects of several types.
    let session = unsafe { session.cast_unchecked::<CFString, CFType>() };
    let value = session.get(&CFString::from_str(key))?;
    if let Some(yes) = value.downcast_ref::<CFBoolean>() {
        return Some(yes.as_bool());
    }
    value.downcast_ref::<CFNumber>()?.as_i32().map(|n| n != 0)
}
