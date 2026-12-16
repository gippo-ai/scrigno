//! A text buffer for secrets typed or pasted into the window (master password, Secret Key,
//! passphrases, imported keys). It is wiped when cleared or dropped, instead of leaving the
//! characters behind in freed heap memory the way a plain `String` does.
//!
//! Capacity is reserved up front: a `String` that grows moves to a new allocation and abandons the
//! old one unwiped, so a buffer that never outgrows its capacity never leaves a copy behind.

#![allow(
    unsafe_code,
    reason = "wipes the unused part of a String's buffer, which safe code cannot reach"
)]

use eframe::egui::text::CharIndex;
use eframe::egui::{self, TextBuffer};
use std::ops::{Deref, Range};
use zeroize::{Zeroize, Zeroizing};

/// Enough for any password or passphrase.
const SHORT: usize = 512;
/// Enough for a pasted PEM of an RSA 4096 private key.
const KEY: usize = 8 * 1024;

#[derive(Default)]
pub(super) struct SecretText(Zeroizing<String>);

impl SecretText {
    /// For passwords, passphrases and the Secret Key.
    pub(super) fn new() -> Self {
        Self(Zeroizing::new(String::with_capacity(SHORT)))
    }

    /// For a pasted private key.
    pub(super) fn for_key() -> Self {
        Self(Zeroizing::new(String::with_capacity(KEY)))
    }

    /// Wipe the contents, keeping the reserved capacity.
    pub(super) fn clear(&mut self) {
        self.0.zeroize();
    }

    /// Replace the contents with `text`, wiping what was there.
    pub(super) fn set(&mut self, text: &str) {
        self.clear();
        self.0.push_str(text);
    }

    /// A copy that wipes itself when dropped, for handing the secret to another thread.
    pub(super) fn to_zeroizing(&self) -> Zeroizing<String> {
        Zeroizing::new(self.0.as_str().to_owned())
    }
}

impl Deref for SecretText {
    type Target = str;
    fn deref(&self) -> &str {
        self.0.as_str()
    }
}

impl PartialEq for SecretText {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl TextBuffer for SecretText {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self.0.as_str()
    }

    fn insert_text(&mut self, text: &str, char_index: CharIndex) -> usize {
        TextBuffer::insert_text(&mut *self.0, text, char_index)
    }

    fn delete_char_range(&mut self, char_range: Range<CharIndex>) {
        // `drain` shifts the tail left and leaves stale bytes past the new length, so wipe them
        TextBuffer::delete_char_range(&mut *self.0, char_range);
        wipe_spare_capacity(&mut self.0);
    }

    fn clear(&mut self) {
        self.0.zeroize();
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Self>()
    }
}

/// Zero the bytes between a string's length and its capacity.
fn wipe_spare_capacity(s: &mut String) {
    let len = s.len();
    // SAFETY: only bytes past `len` are written, and they are not part of the string's contents.
    unsafe {
        let spare = std::slice::from_raw_parts_mut(s.as_mut_vec().as_mut_ptr().add(len), s.capacity() - len);
        spare.zeroize();
    }
}

/// Throw away what egui remembers for undo in the text field `id`.
///
/// `TextEdit` keeps every earlier state of the text, whatever the field is for, so a master password typed and then wiped
/// from our own buffer could be brought back by Cmd+Z in the empty field on the lock screen. Forgetting the history right
/// after the field is drawn keeps it empty; the text it held is freed, and the global allocator wipes it.
pub(super) fn forget_undo(ctx: &egui::Context, id: egui::Id) {
    if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id) {
        state.clear_undoer();
        state.store(ctx, id);
    }
}

/// Adding a text field that holds a secret: the same as `ui.add`, then `forget_undo`.
pub(super) trait SecretUi {
    fn secret_edit(&mut self, edit: egui::TextEdit<'_>) -> egui::Response;
}

impl SecretUi for egui::Ui {
    fn secret_edit(&mut self, edit: egui::TextEdit<'_>) -> egui::Response {
        let response = self.add(edit);
        forget_undo(self.ctx(), response.id);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_like_a_string_and_wipes_on_clear() {
        let mut s = SecretText::new();
        s.insert_text("hunter2", CharIndex(0));
        assert_eq!(&*s, "hunter2");
        s.delete_char_range(CharIndex(0)..CharIndex(3));
        assert_eq!(&*s, "ter2");
        let ptr = s.0.as_ptr();
        let cap = s.0.capacity();
        s.clear();
        assert!(s.is_empty());
        // the buffer is still there (no reallocation) and holds only zeros
        // SAFETY: `ptr` and `cap` are the live buffer of `s`, which has not been dropped or reallocated.
        let bytes = unsafe { std::slice::from_raw_parts(ptr, cap) };
        assert!(bytes.iter().all(|b| *b == 0));
    }

    #[test]
    fn deleting_wipes_the_tail() {
        let mut s = SecretText::new();
        s.insert_text("abcdef", CharIndex(0));
        let ptr = s.0.as_ptr();
        s.delete_char_range(CharIndex(3)..CharIndex(6));
        // SAFETY: bytes 3..6 lie inside the buffer's reserved capacity (512), which is still allocated.
        let bytes = unsafe { std::slice::from_raw_parts(ptr.add(3), 3) };
        assert_eq!(bytes, [0, 0, 0]);
    }

    #[test]
    fn capacity_is_reserved_for_typical_use() {
        assert!(SecretText::new().0.capacity() >= SHORT);
        assert!(SecretText::for_key().0.capacity() >= KEY);
    }

    /// Run one frame of a single text field at `time`, with these events, and return what the buffer holds afterwards.
    fn frame(
        ctx: &egui::Context,
        buf: &mut SecretText,
        id: egui::Id,
        time: f64,
        events: Vec<egui::Event>,
        forget: bool,
    ) {
        let raw = egui::RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            ui.memory_mut(|m| m.request_focus(id));
            let response = ui.add(egui::TextEdit::singleline(buf).id(id).password(true));
            if forget {
                forget_undo(ui.ctx(), response.id);
            }
        });
        // nothing paints in a test: the texture changes egui produced have no one to take them
        output.textures_delta.clear();
    }

    /// The lock-screen scenario: type a password, pause, have the app wipe the field (as locking does), then press Cmd+Z.
    fn undo_after_wipe(forget: bool) -> String {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("master-password");
        let mut buf = SecretText::new();
        frame(&ctx, &mut buf, id, 0.0, vec![], forget);
        frame(
            &ctx,
            &mut buf,
            id,
            0.1,
            vec![egui::Event::Text("hunter2-master".into())],
            forget,
        );
        // the app repaints twice a second, so egui records the full text as an undo point during a pause
        for t in 1..8 {
            frame(&ctx, &mut buf, id, 0.1 + t as f64 * 0.5, vec![], forget);
        }
        buf.clear();
        frame(&ctx, &mut buf, id, 5.0, vec![], forget);
        assert!(buf.is_empty());
        let undo = egui::Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        frame(&ctx, &mut buf, id, 5.5, vec![undo], forget);
        buf.to_string()
    }

    #[test]
    fn undo_cannot_bring_back_a_wiped_secret() {
        // without the workaround egui does exactly that, which is why the workaround exists
        assert_eq!(
            undo_after_wipe(false),
            "hunter2-master",
            "if this fails egui changed: reconsider forget_undo"
        );
        assert_eq!(undo_after_wipe(true), "", "the wiped password must stay wiped");
    }

    #[test]
    fn every_secret_field_goes_through_secret_edit() {
        // a password field added with a plain `ui.add` would keep its undo history: the call must be `secret_edit`
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().filter_map(Result::ok) {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/ui"),
            &mut files,
        );
        for file in files.iter().filter(|f| f.file_name().is_some_and(|n| n != "secret.rs")) {
            let text = std::fs::read_to_string(file).unwrap();
            for (at, _) in text.match_indices(".password(true)") {
                let before = &text[at.saturating_sub(260)..at];
                assert!(
                    before.contains("secret_edit("),
                    "{} adds a password field without secret_edit",
                    file.display()
                );
            }
        }
    }
}
