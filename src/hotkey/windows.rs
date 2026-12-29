//! Windows: `RegisterHotKey`. The combination belongs to the thread that asked for it, which has to wait for messages: it
//! gets one of its own.
#![allow(unsafe_code, reason = "calls the Windows message API")]

use super::{Key, Keys};
use std::sync::mpsc::channel;
use std::thread::JoinHandle;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_F1, VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT};

const ID: i32 = 1;

pub(super) struct Held {
    thread: u32,
    waiting: Option<JoinHandle<()>>,
}

pub(super) fn hold(keys: Keys, pressed: Box<dyn Fn() + Send>) -> Option<Held> {
    let (modifiers, code) = (modifiers(keys), code(keys.key)?);
    let (say, said) = channel();
    let waiting = std::thread::spawn(move || {
        // SAFETY: plain numbers; no window, so the messages come to this thread, and the call makes its queue.
        let taken = unsafe { RegisterHotKey(std::ptr::null_mut(), ID, modifiers, code) } != 0;
        // SAFETY: takes nothing and cannot fail.
        let _ = say.send(taken.then(|| unsafe { GetCurrentThreadId() }));
        if !taken {
            return;
        }
        let mut message = MSG::default();
        // SAFETY: `message` is a live local; no window means every message of this thread. Zero is WM_QUIT, less an error.
        while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
            if message.message == WM_HOTKEY {
                pressed();
            }
        }
        // SAFETY: the combination this same thread took above.
        unsafe { UnregisterHotKey(std::ptr::null_mut(), ID) };
    });
    let thread = said.recv().ok().flatten()?;
    Some(Held {
        thread,
        waiting: Some(waiting),
    })
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: plain numbers. The thread is still ours: it ends only at this message, and was not joined yet.
        let told = unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) } != 0;
        if told && let Some(waiting) = self.waiting.take() {
            let _ = waiting.join();
        }
    }
}

fn modifiers(keys: Keys) -> u32 {
    let held = [
        (keys.control, MOD_CONTROL),
        (keys.alt, MOD_ALT),
        (keys.shift, MOD_SHIFT),
    ];
    let held = held.into_iter().filter(|(held, _)| *held).map(|(_, bit)| bit);
    // once for each press, however long it is held
    held.fold(MOD_NOREPEAT, |all, bit| all | bit)
}

/// The virtual key code: letters and digits are their own.
fn code(key: Key) -> Option<u32> {
    match key {
        Key::Space => Some(u32::from(VK_SPACE)),
        Key::Char(c) => Some(u32::from(c)),
        Key::Function(n) => Some(u32::from(VK_F1) + u32::from(n.checked_sub(1)?)),
    }
}
