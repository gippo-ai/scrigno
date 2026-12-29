//! Windows: the window in front, and the process it belongs to. The process in front may name the next one.
#![allow(unsafe_code, reason = "asks the window manager, whose calls take raw handles")]

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow};

pub(super) struct Screen;

/// The window in front, and whether it is one of this program's.
fn front() -> Option<(HWND, bool)> {
    // SAFETY: takes nothing; null, for no window, is checked below.
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return None;
    }
    let mut process = 0;
    // SAFETY: a window closed in the meantime makes the call fail and leaves `process`, a live local, at zero.
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    Some((window, process == std::process::id()))
}

impl super::Desk for Screen {
    type Program = HWND;

    fn other_in_front(&self) -> Option<HWND> {
        front().filter(|(_, ours)| !ours).map(|(window, _)| window)
    }

    fn ours(&self) -> bool {
        front().is_some_and(|(_, ours)| ours)
    }

    fn bring(&self, window: HWND) {
        // SAFETY: the handle is only compared with the system's own list: one that is gone makes the call fail.
        unsafe { SetForegroundWindow(window) };
    }
}

/// Nothing to do: a window that is always on top is over the others here.
pub(super) fn show_over_everything(_: &str) -> bool {
    false
}
