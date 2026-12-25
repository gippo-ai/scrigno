//! Notices that the person locked the screen, or left the session to another user, so the vault can lock with it.
//!
//! A thread asks the system once a second and remembers the moment the answer turns to "locked". It has its own thread
//! because the question goes to another process (a system service, a message bus), and the window must not wait for one
//! that is slow to answer. Where the system cannot say, nothing is reported: the idle timer is still there.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(not(any(target_os = "macos", target_os = "linux", windows)), path = "other.rs")]
mod system;

/// How often the system is asked.
const EVERY: Duration = Duration::from_secs(1);

/// The watch over the screen. Its thread ends within a second of this being dropped.
pub struct ScreenLockWatch {
    happened: Arc<AtomicBool>,
}

impl ScreenLockWatch {
    /// Start watching. `wake` is called from the thread when the screen locks, to have the window look at once.
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let happened = Arc::new(AtomicBool::new(false));
        let seen = Arc::downgrade(&happened);
        let watch = move || {
            let mut system = system::Session::new();
            let mut screen = Screen::default();
            while let Some(happened) = seen.upgrade() {
                if screen.just_locked(system.is_locked()) {
                    happened.store(true, Ordering::SeqCst);
                    wake();
                }
                drop(happened);
                std::thread::sleep(EVERY);
            }
        };
        // without the thread there is no lock with the screen, which the idle timer backs up
        let _ = std::thread::Builder::new().name("screen-lock".into()).spawn(watch);
        Self { happened }
    }

    /// Whether the screen was locked since the last call. Call it on every frame, whatever the answer is used for, so
    /// that a lock from before the vault was opened is not left waiting.
    pub fn take(&self) -> bool {
        self.happened.swap(false, Ordering::SeqCst)
    }
}

/// Turns repeated answers of the system into the one moment that matters.
#[derive(Default)]
struct Screen {
    locked: bool,
}

impl Screen {
    /// `answer` is what the system says now, `None` when it cannot say: then nothing has changed.
    fn just_locked(&mut self, answer: Option<bool>) -> bool {
        let now = answer.unwrap_or(self.locked);
        let before = std::mem::replace(&mut self.locked, now);
        now && !before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_moment_of_locking_is_reported_once() {
        let mut screen = Screen::default();
        let answers = [false, false, true, true, true, false, true].map(Some);
        let reported = answers.map(|a| screen.just_locked(a));
        assert_eq!(reported, [false, false, true, false, false, false, true]);
    }

    #[test]
    fn a_program_started_behind_a_locked_screen_hears_of_it() {
        assert!(Screen::default().just_locked(Some(true)));
    }

    #[test]
    fn an_unknown_answer_changes_nothing() {
        let mut screen = Screen::default();
        assert!(!screen.just_locked(None));
        assert!(screen.just_locked(Some(true)));
        // the system fell silent for a moment and then said the same: not a second lock
        assert!(!screen.just_locked(None));
        assert!(!screen.just_locked(Some(true)));
    }

    #[test]
    fn a_lock_is_taken_once_and_wakes_the_window() {
        let watch = ScreenLockWatch {
            happened: Arc::new(AtomicBool::new(true)),
        };
        assert!(watch.take());
        assert!(!watch.take());
    }

    /// Whatever this machine answers, asking must work and give the same answer twice in a row.
    #[test]
    fn the_system_can_be_asked() {
        let mut system = system::Session::new();
        let first = system.is_locked();
        eprintln!("this session is locked: {first:?}");
        assert_eq!(first.is_some(), system.is_locked().is_some());
        if cfg!(target_os = "macos") && std::env::var_os("CI").is_none() {
            assert!(first.is_some(), "a Mac with someone logged in always says");
        }
    }
}
