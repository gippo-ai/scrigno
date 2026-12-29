//! Systems without a shortcut for every program: X11 has them, Wayland only through a portal few desktops offer.

pub(super) struct Held;

pub(super) fn hold(_: super::Keys, _: Box<dyn Fn() + Send>) -> Option<Held> {
    None
}
