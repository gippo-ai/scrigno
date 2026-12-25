//! Idle time and suspend detection that survive the machine going to sleep.
//!
//! On macOS and Linux `Instant` does not count while the machine sleeps, so a timer built on it alone would
//! let a laptop closed for hours wake up still unlocked. The wall clock keeps running. Comparing how far each
//! clock moved between two looks shows when the machine was suspended, and taking the larger of the two for
//! idle time makes the auto-lock honest. On Windows `Instant` counts sleep too, so idle time needs no care there, and
//! the suspend is noticed with the one system clock that does stop (`awake`).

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

/// Time on a clock that stops while the machine is suspended, from a starting point that means nothing.
#[cfg(not(windows))]
fn awake() -> Duration {
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    START.elapsed()
}

/// Time on a clock that stops while the machine is suspended, from a starting point that means nothing.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the only clock on Windows that stops during sleep has no safe wrapper"
)]
fn awake() -> Duration {
    let mut ticks = 0u64;
    // SAFETY: `ticks` is a local the call writes to.
    unsafe { windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime(&mut ticks) };
    // in units of 100 ns
    Duration::from_micros(ticks / 10)
}

/// Notices that the machine was suspended between two calls.
pub struct SleepWatch {
    awake: Duration,
    wall: SystemTime,
}

impl SleepWatch {
    pub fn new() -> Self {
        Self {
            awake: awake(),
            wall: SystemTime::now(),
        }
    }

    /// Call often (every frame). Returns roughly how long the machine slept since the previous call, when it did.
    pub fn observe(&mut self) -> Option<Duration> {
        self.observe_at(awake(), SystemTime::now())
    }

    fn observe_at(&mut self, awake: Duration, wall: SystemTime) -> Option<Duration> {
        let ran = awake.saturating_sub(self.awake);
        let passed = wall.duration_since(self.wall).unwrap_or_default();
        self.awake = awake;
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
        let (m, w) = (S(100), SystemTime::now());
        let mut watch = SleepWatch { awake: m, wall: w };
        // half a second between frames, both clocks agree
        assert_eq!(watch.observe_at(m + S(1), w + S(1)), None);
        // a long stall of the app itself (window hidden for an hour) moves both clocks equally
        assert_eq!(watch.observe_at(m + S(3601), w + S(3601)), None);
    }

    #[test]
    fn a_sleep_shows_as_the_wall_clock_running_ahead() {
        let (m, w) = (S(100), SystemTime::now());
        let mut watch = SleepWatch { awake: m, wall: w };
        // 8 hours asleep: the monotonic clock advanced one second, the wall clock 8 hours
        let slept = watch.observe_at(m + S(1), w + S(8 * 3600 + 1));
        assert_eq!(slept, Some(S(8 * 3600)));
        // and it is reported once, not on every later frame
        assert_eq!(watch.observe_at(m + S(2), w + S(8 * 3600 + 2)), None);
    }

    #[test]
    fn small_clock_adjustments_and_backward_jumps_are_ignored() {
        let (m, w) = (S(100), SystemTime::now());
        let mut watch = SleepWatch { awake: m, wall: w };
        assert_eq!(
            watch.observe_at(m + S(1), w + S(5)),
            None,
            "a 4 s step is under the gap"
        );
        assert_eq!(watch.observe_at(m + S(2), w), None, "clock set backwards");
    }

    #[test]
    fn the_clock_for_time_awake_runs_with_the_others() {
        let (a, b) = (awake(), Instant::now());
        std::thread::sleep(Duration::from_millis(60));
        let (ran, passed) = (awake() - a, b.elapsed());
        assert!(ran >= Duration::from_millis(30), "{ran:?}");
        assert!(ran <= passed + Duration::from_millis(50), "{ran:?} against {passed:?}");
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
