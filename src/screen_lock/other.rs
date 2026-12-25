//! Systems without a known way to tell.

pub(super) struct Session;

impl Session {
    pub(super) fn new() -> Self {
        Self
    }

    pub(super) fn is_locked(&mut self) -> Option<bool> {
        None
    }
}
