//! Gives the front of the screen back. A request (an SSH signature, a secret, a passkey) brings Scrigno's window over the
//! program the person was using; once it is answered, that program should be in front again, with nothing to put away.
//!
//! It is given back only if Scrigno took it: not when the person was in Scrigno already, nor when they have gone
//! somewhere else since. Linux desktops do not let a program do this, so there the window stays.

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(any(target_os = "macos", windows)), path = "other.rs")]
mod system;

/// What the system can say and do about the program in front.
trait Desk {
    type Program;
    /// The program in front, unless it is this one or the system does not say.
    fn other_in_front(&self) -> Option<Self::Program>;
    /// Whether this program is in front, or a window of its has the keyboard over the one that is.
    fn ours(&self) -> bool;
    fn bring(&self, program: Self::Program);
}

/// Whose place Scrigno took, while a request waits.
struct Place<D: Desk> {
    desk: D,
    before: Option<D::Program>,
}

impl<D: Desk> Place<D> {
    fn take(&mut self) {
        if let Some(program) = self.desk.other_in_front() {
            self.before = Some(program);
        }
    }

    fn give_back(&mut self) {
        if let Some(program) = self.before.take()
            && self.desk.ours()
        {
            self.desk.bring(program);
        }
    }
}

/// The front of the screen, taken for a request and given back after it.
pub struct Foreground(Place<system::Screen>);

impl Foreground {
    pub fn new() -> Self {
        Self(Place {
            desk: system::Screen,
            before: None,
        })
    }

    /// Call it just before the window is brought forward.
    pub fn take(&mut self) {
        self.0.take();
    }

    /// Whether a program waits to have the front back.
    pub fn taken(&self) -> bool {
        self.0.before.is_some()
    }

    /// Nothing waits for an answer any more. Harmless when nothing was taken.
    pub fn give_back(&mut self) {
        self.0.give_back();
    }

    /// Scrigno has something to say after the answer: stay in front.
    pub fn stay(&mut self) {
        self.0.before = None;
    }
}

/// Show this program's window called `title` over any other program, one in full screen too, with the keyboard. `false` where the
/// system has nothing special for it: the window is then shown and brought forward like any other.
pub fn show_over_everything(title: &str) -> bool {
    system::show_over_everything(title)
}

/// Tells a request the person has not been called for yet from one that is already on screen.
#[derive(Default)]
pub struct Bell {
    rung: Option<u64>,
}

impl Bell {
    /// Whether to call the person, given the number of the request on screen. It is by number because one may be taken
    /// back and another come between two looks.
    pub fn rings(&mut self, on_screen: Option<u64>) -> bool {
        let new = on_screen.is_some() && on_screen != self.rung;
        self.rung = on_screen;
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const SCRIGNO: &str = "scrigno";

    /// A screen with the name of the program in front.
    struct Fake(RefCell<&'static str>);

    impl Desk for Fake {
        type Program = &'static str;
        fn other_in_front(&self) -> Option<&'static str> {
            Some(*self.0.borrow()).filter(|p| *p != SCRIGNO)
        }
        fn ours(&self) -> bool {
            *self.0.borrow() == SCRIGNO
        }
        fn bring(&self, program: &'static str) {
            *self.0.borrow_mut() = program;
        }
    }

    fn place(front: &'static str) -> Place<Fake> {
        Place {
            desk: Fake(RefCell::new(front)),
            before: None,
        }
    }

    fn request(p: &mut Place<Fake>) {
        p.take();
        p.desk.bring(SCRIGNO);
    }

    #[test]
    fn the_program_that_was_in_front_is_in_front_again() {
        let mut p = place("browser");
        request(&mut p);
        // a second request while the first is on screen does not make it forget
        request(&mut p);
        p.give_back();
        assert_eq!(*p.desk.0.borrow(), "browser");
        // only once: later the person may open Scrigno on purpose
        p.desk.bring(SCRIGNO);
        p.give_back();
        assert_eq!(*p.desk.0.borrow(), SCRIGNO);
    }

    #[test]
    fn the_person_is_called_once_for_each_request() {
        let mut bell = Bell::default();
        let looks = [
            (None, false),
            (Some(1), true),
            (Some(1), false),
            // answered, then another
            (None, false),
            (None, false),
            (Some(2), true),
            // taken back, and asked again before anyone looked
            (Some(3), true),
            (Some(3), false),
        ];
        for (n, (on_screen, rings)) in looks.into_iter().enumerate() {
            assert_eq!(bell.rings(on_screen), rings, "look {n}");
        }
    }

    #[test]
    fn a_person_who_was_in_scrigno_stays_there() {
        let mut p = place(SCRIGNO);
        request(&mut p);
        p.give_back();
        assert_eq!(*p.desk.0.borrow(), SCRIGNO);
    }

    #[test]
    fn a_person_who_has_gone_elsewhere_is_left_there() {
        let mut p = place("browser");
        request(&mut p);
        p.desk.bring("editor");
        p.give_back();
        assert_eq!(*p.desk.0.borrow(), "editor");
    }
}
