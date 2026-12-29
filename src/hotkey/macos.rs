//! macOS: `RegisterEventHotKey`, from Carbon. The one way that needs no permission; it is still there on current versions
//! and has no newer counterpart.
#![allow(unsafe_code, reason = "Carbon's event functions are a C interface")]

use super::{Key, Keys};
use std::ffi::c_void;
use std::ptr;

type Ref = *mut c_void;
type Handler = unsafe extern "C" fn(call: Ref, event: Ref, data: *mut c_void) -> i32;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn InstallEventHandler(
        target: Ref,
        handler: Handler,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        out: *mut Ref,
    ) -> i32;
    fn RemoveEventHandler(handler: Ref) -> i32;
    fn RegisterEventHotKey(code: u32, modifiers: u32, id: HotKeyId, target: Ref, options: u32, out: *mut Ref) -> i32;
    fn UnregisterEventHotKey(hot_key: Ref) -> i32;
}

const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const ID: HotKeyId = HotKeyId {
    signature: u32::from_be_bytes(*b"Scrg"),
    id: 1,
};

type Pressed = Box<dyn Fn() + Send>;

pub(super) struct Held {
    hot_key: Ref,
    handler: Ref,
    /// What the handler calls: from `Box::into_raw`, freed when the handler is gone.
    pressed: *mut Pressed,
}

/// Runs on the main thread, from the application's event loop. Scrigno registers one combination: it is that one.
unsafe extern "C" fn on_event(_: Ref, _: Ref, data: *mut c_void) -> i32 {
    // SAFETY: `data` is the `pressed` of a `Held`, which removes this handler before it frees it.
    let pressed = unsafe { &*data.cast::<Pressed>() };
    pressed();
    0
}

pub(super) fn hold(keys: Keys, pressed: Pressed) -> Option<Held> {
    objc2::MainThreadMarker::new()?;
    let code = code(keys.key)?;
    let mut held = Held {
        hot_key: ptr::null_mut(),
        handler: ptr::null_mut(),
        pressed: Box::into_raw(Box::new(pressed)),
    };
    let kind = EventType {
        class: KEYBOARD,
        kind: HOT_KEY_PRESSED,
    };
    // SAFETY: on the main thread. `kind` is read during the call; `data` lives until `Held::drop` has removed the handler;
    // the result goes to a live field.
    let installed = unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            on_event,
            1,
            &kind,
            held.pressed.cast(),
            &mut held.handler,
        )
    };
    if installed != 0 {
        return None;
    }
    // SAFETY: on the main thread, plain numbers in, and the result goes to a live field.
    let registered = unsafe {
        RegisterEventHotKey(
            code,
            modifiers(keys),
            ID,
            GetApplicationEventTarget(),
            0,
            &mut held.hot_key,
        )
    };
    (registered == 0).then_some(held)
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: both came from the calls in `hold`, or are null and left alone; each is given back once.
        unsafe {
            if !self.hot_key.is_null() {
                UnregisterEventHotKey(self.hot_key);
            }
            if !self.handler.is_null() {
                RemoveEventHandler(self.handler);
            }
        }
        // SAFETY: from `Box::into_raw` in `hold`, and the handler that read it was removed just above.
        drop(unsafe { Box::from_raw(self.pressed) });
    }
}

/// Carbon's modifier bits (`cmdKey`, `shiftKey`, `optionKey`, `controlKey`).
fn modifiers(keys: Keys) -> u32 {
    [
        (keys.command, 1 << 8),
        (keys.shift, 1 << 9),
        (keys.alt, 1 << 11),
        (keys.control, 1 << 12),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .map(|(_, bit)| bit)
    .sum()
}

/// The place of a key on the keyboard (`kVK_…` in Carbon's `Events.h`).
fn code(key: Key) -> Option<u32> {
    const CHARS: [(char, u32); 36] = [
        ('A', 0),
        ('S', 1),
        ('D', 2),
        ('F', 3),
        ('H', 4),
        ('G', 5),
        ('Z', 6),
        ('X', 7),
        ('C', 8),
        ('V', 9),
        ('B', 11),
        ('Q', 12),
        ('W', 13),
        ('E', 14),
        ('R', 15),
        ('Y', 16),
        ('T', 17),
        ('1', 18),
        ('2', 19),
        ('3', 20),
        ('4', 21),
        ('6', 22),
        ('5', 23),
        ('9', 25),
        ('7', 26),
        ('8', 28),
        ('0', 29),
        ('O', 31),
        ('U', 32),
        ('I', 34),
        ('P', 35),
        ('L', 37),
        ('J', 38),
        ('K', 40),
        ('N', 45),
        ('M', 46),
    ];
    const FUNCTIONS: [u32; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    match key {
        Key::Space => Some(49),
        Key::Char(c) => CHARS.iter().find(|(of, _)| *of == c).map(|(_, code)| *code),
        Key::Function(n) => FUNCTIONS.get(usize::from(n).checked_sub(1)?).copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_that_may_be_chosen_has_its_own_place() {
        let keys = ('A'..='Z')
            .chain('0'..='9')
            .map(Key::Char)
            .chain((1..=12).map(Key::Function))
            .chain([Key::Space]);
        let codes: Vec<u32> = keys.map(|k| code(k).unwrap_or_else(|| panic!("{k:?}"))).collect();
        let different: std::collections::HashSet<_> = codes.iter().collect();
        assert_eq!((codes.len(), different.len()), (49, 49));
        assert_eq!(code(Key::Function(0)), None);
        assert_eq!(code(Key::Function(13)), None);
    }

    #[test]
    fn modifiers_are_the_ones_of_carbon() {
        let all = Keys {
            control: true,
            alt: true,
            shift: true,
            command: true,
            key: Key::Space,
        };
        assert_eq!(modifiers(all), 0x0100 + 0x0200 + 0x0800 + 0x1000);
        assert_eq!(modifiers(Keys::default()), 0x0200 + 0x0800, "⌥⇧");
    }
}
