//! Idle time and suspend detection that survive the machine going to sleep.
//!
//! On macOS and Linux `Instant` does not count while the machine sleeps, so a timer built on it alone would
//! let a laptop closed for hours wake up still unlocked. The wall clock keeps running. Comparing how far each
//! clock moved between two looks shows when the machine was suspended, and taking the larger of the two for
//! idle time makes the auto-lock honest. Where `Instant` also counts sleep (Windows) there is nothing to
//! detect and nothing is lost: both clocks agree.

use std::time::{Duration, Instant, SystemTime};

/// The wall clock must outrun the monotonic one by at least this much to count as a suspend. It absorbs
/// ordinary clock slew, and a small NTP step is not mistaken for a sleep.
const SUSPEND_GAP: Duration = Duration::from_secs(10);

/// When the person last did something, read on both clocks.
pub struct Activity {
    mono: Instant,
    wall: SystemTime,
}

impl Activity {
    pub fn now() -> Self {
        Self {
            mono: Instant::now(),
            wall: SystemTime::now(),
        }
    }

    /// An activity that happened `ago` ago, for tests of timeouts.
    #[cfg(test)]
    pub fn ago(ago: Duration) -> Self {
        Self {
            mono: Instant::now().checked_sub(ago).unwrap_or_else(Instant::now),
            wall: SystemTime::now() - ago,
        }
    }

    pub fn touch(&mut self) {
        *self = Self::now();
    }

    /// Time since the last activity, sleep included. A clock set backwards never shortens it.
    pub fn elapsed(&self) -> Duration {
        self.elapsed_at(Instant::now(), SystemTime::now())
    }

    fn elapsed_at(&self, mono: Instant, wall: SystemTime) -> Duration {
        mono.saturating_duration_since(self.mono)
            .max(wall.duration_since(self.wall).unwrap_or_default())
    }
}

/// Notices that the machine was suspended between two calls.
pub struct SleepWatch {
    mono: Instant,
    wall: SystemTime,
}

impl SleepWatch {
    pub fn new() -> Self {
        Self {
            mono: Instant::now(),
            wall: SystemTime::now(),
        }
    }

    /// Call often (every frame). Returns roughly how long the machine slept since the previous call, when it did.
    pub fn observe(&mut self) -> Option<Duration> {
        self.observe_at(Instant::now(), SystemTime::now())
    }

    fn observe_at(&mut self, mono: Instant, wall: SystemTime) -> Option<Duration> {
        let ran = mono.saturating_duration_since(self.mono);
        let passed = wall.duration_since(self.wall).unwrap_or_default();
        self.mono = mono;
        self.wall = wall;
        passed.checked_sub(ran).filter(|gap| *gap >= SUSPEND_GAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn a_normal_gap_is_not_a_sleep() {
        let (m, w) = (Instant::now(), SystemTime::now());
        let mut watch = SleepWatch { mono: m, wall: w };
        // half a second between frames, both clocks agree
        assert_eq!(watch.observe_at(m + S(1), w + S(1)), None);
        // a long stall of the app itself (window hidden for an hour) moves both clocks equally
        assert_eq!(watch.observe_at(m + S(3601), w + S(3601)), None);
    }

    #[test]
    fn a_sleep_shows_as_the_wall_clock_running_ahead() {
        let (m, w) = (Instant::now(), SystemTime::now());
        let mut watch = SleepWatch { mono: m, wall: w };
        // 8 hours asleep: the monotonic clock advanced one second, the wall clock 8 hours
        let slept = watch.observe_at(m + S(1), w + S(8 * 3600 + 1));
        assert_eq!(slept, Some(S(8 * 3600)));
        // and it is reported once, not on every later frame
        assert_eq!(watch.observe_at(m + S(2), w + S(8 * 3600 + 2)), None);
    }

    #[test]
    fn small_clock_adjustments_and_backward_jumps_are_ignored() {
        let (m, w) = (Instant::now(), SystemTime::now());
        let mut watch = SleepWatch { mono: m, wall: w };
        assert_eq!(
            watch.observe_at(m + S(1), w + S(5)),
            None,
            "a 4 s step is under the gap"
        );
        assert_eq!(watch.observe_at(m + S(2), w), None, "clock set backwards");
    }

    #[test]
    fn idle_time_counts_the_sleep() {
        let (m, w) = (Instant::now(), SystemTime::now());
        let a = Activity { mono: m, wall: w };
        // monotonic says 30 s, the wall clock says the lid was closed for 3 hours
        assert_eq!(a.elapsed_at(m + S(30), w + S(3 * 3600)), S(3 * 3600));
        // a clock set backwards cannot make the person look more recently active
        assert_eq!(a.elapsed_at(m + S(30), w - S(100)), S(30));
    }
}
