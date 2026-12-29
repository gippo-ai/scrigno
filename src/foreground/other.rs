//! Elsewhere the desktop alone decides which window is in front.

pub(super) struct Screen;

impl super::Desk for Screen {
    type Program = std::convert::Infallible;

    fn other_in_front(&self) -> Option<Self::Program> {
        None
    }

    fn ours(&self) -> bool {
        false
    }

    fn bring(&self, program: Self::Program) {
        match program {}
    }
}

/// Nothing asks for it here: there is no quick search.
pub(super) fn show_over_everything(_: &str) -> bool {
    false
}
