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
