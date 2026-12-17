//! Checking for and installing a new version from the window (see `crate::update`).
//!
//! Network work runs on a thread; the window reads its progress from `Phase`. The choice to check automatically and
//! the time of the last check are kept in a small plain file beside the vault (`updates`): not secret, readable on the
//! lock screen, and absent until the person checks or turns automatic checks on. Unless `auto=on` is in it, nothing is
//! ever checked by itself.

use crate::update::{self, Installed, Release, Version};
use crate::vault::data_dir;
use eframe::egui;
use std::sync::{Arc, Mutex};

/// An automatic check runs at most once a day.
const DAILY: i64 = 24 * 60 * 60;

pub(super) enum Phase {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading { read: u64, total: u64 },
    Installed(Installed),
    Failed(String),
}

pub(super) struct Updates {
    phase: Arc<Mutex<Phase>>,
    /// Check once a day by itself. Off unless the person turns it on.
    pub(super) auto: bool,
    /// When GitHub was last asked (Unix seconds).
    pub(super) last_check: Option<i64>,
    /// The window offering the new version is open.
    pub(super) window: bool,
    /// The version the person said "later" to: an automatic check does not offer it again.
    later: Option<Version>,
    /// The last check was asked for by the person (its outcome is shown), not run by itself (only news is shown).
    manual: bool,
}

impl Updates {
    pub(super) fn load() -> Updates {
        let text = std::fs::read_to_string(data_dir().join("updates")).unwrap_or_default();
        let (auto, last_check) = parse(&text);
        Updates {
            phase: Arc::new(Mutex::new(Phase::Idle)),
            auto,
            last_check,
            window: false,
            later: None,
            manual: false,
        }
    }

    /// Remembers the choice and the last check. A failure only means they are not kept for the next start.
    pub(super) fn save(&self) {
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("updates"), render(self.auto, self.last_check));
    }

    /// Runs `f` on the current phase.
    pub(super) fn with<R>(&self, f: impl FnOnce(&Phase) -> R) -> R {
        f(&self.phase.lock().unwrap_or_else(|p| p.into_inner()))
    }

    fn set(phase: &Mutex<Phase>, p: Phase) {
        *phase.lock().unwrap_or_else(|p| p.into_inner()) = p;
    }

    fn busy(&self) -> bool {
        self.with(|p| matches!(p, Phase::Checking | Phase::Downloading { .. } | Phase::Installed(_)))
    }

    /// Whether a check was asked for and its outcome should be shown on the settings card.
    pub(super) fn manual(&self) -> bool {
        self.manual
    }

    /// Asks GitHub for the latest release, on a thread.
    pub(super) fn check(&mut self, ctx: &egui::Context, manual: bool) {
        if self.busy() {
            return;
        }
        self.manual = manual;
        self.last_check = Some(crate::time::now());
        self.save();
        Self::set(&self.phase, Phase::Checking);
        let (phase, ctx) = (self.phase.clone(), ctx.clone());
        std::thread::spawn(move || {
            let next = match update::check() {
                Ok(Some(r)) => Phase::Available(r),
                Ok(None) => Phase::UpToDate,
                Err(e) => Phase::Failed(e),
            };
            Self::set(&phase, next);
            ctx.request_repaint();
        });
    }

    /// The daily check, when the person turned it on and a day has passed. Called from `App::logic`.
    pub(super) fn tick(&mut self, ctx: &egui::Context) {
        if self.auto && due(self.last_check, crate::time::now()) {
            self.check(ctx, false);
        }
        // news from a check: the window opens for a newer version not already put off
        let offer = self.with(|p| match p {
            Phase::Available(r) => Some(r.version),
            _ => None,
        });
        if let Some(v) = offer
            && !self.window
            && (self.manual || self.later != Some(v))
        {
            self.window = true;
        }
    }

    /// The person put the offered version off: an automatic check stays quiet about it.
    pub(super) fn later(&mut self) {
        self.later = self.with(|p| match p {
            Phase::Available(r) => Some(r.version),
            _ => None,
        });
        self.window = false;
        self.manual = false;
    }

    /// Downloads, checks and installs the offered release, on a thread.
    pub(super) fn install(&mut self, ctx: &egui::Context) {
        let Some(release) = self.with(|p| match p {
            Phase::Available(r) => Some(r.clone()),
            _ => None,
        }) else {
            return;
        };
        Self::set(
            &self.phase,
            Phase::Downloading {
                read: 0,
                total: release.archive_size,
            },
        );
        let (phase, ctx) = (self.phase.clone(), ctx.clone());
        std::thread::spawn(move || {
            let progress = |read: u64, total: u64| {
                let total = if total == 0 { release.archive_size } else { total };
                Self::set(&phase, Phase::Downloading { read, total });
                ctx.request_repaint();
            };
            let next = match update::download_and_install(&release, &progress) {
                Ok(done) => Phase::Installed(done),
                Err(e) => Phase::Failed(e),
            };
            Self::set(&phase, next);
            ctx.request_repaint();
        });
    }

    /// Shows `release` as found, with its window open (for the check picture).
    pub(super) fn preview(&mut self, release: Release) {
        Self::set(&self.phase, Phase::Available(release));
        self.window = true;
        self.manual = true;
    }

    /// Starts the new program; the caller then closes this window.
    pub(super) fn relaunch(&self) -> Result<(), String> {
        self.with(|p| match p {
            Phase::Installed(done) => update::relaunch(done),
            _ => Ok(()),
        })
    }
}

/// Whether an automatic check is due: never checked, a day passed, or the clock went back.
fn due(last: Option<i64>, now: i64) -> bool {
    match last {
        None => true,
        Some(t) => now - t >= DAILY || now < t,
    }
}

/// The `updates` file: `auto=on` and `last=<unix seconds>` lines; anything else is ignored.
fn parse(text: &str) -> (bool, Option<i64>) {
    let mut auto = false;
    let mut last = None;
    for line in text.lines() {
        match line.split_once('=').map(|(k, v)| (k.trim(), v)) {
            Some(("auto", v)) => auto = v.trim() == "on",
            Some(("last", v)) => last = v.trim().parse().ok(),
            _ => {}
        }
    }
    (auto, last)
}

fn render(auto: bool, last: Option<i64>) -> String {
    let mut s = format!("auto={}\n", if auto { "on" } else { "off" });
    if let Some(t) = last {
        s.push_str(&format!("last={t}\n"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_round_trips_and_junk_means_off() {
        for (auto, last) in [(true, Some(1_700_000_000)), (false, None), (false, Some(5))] {
            assert_eq!(parse(&render(auto, last)), (auto, last));
        }
        assert_eq!(parse(""), (false, None), "no file: never checks by itself");
        assert_eq!(parse("auto=yes\nlast=soon\n"), (false, None));
        assert_eq!(parse(" auto = on \n"), (true, None));
    }

    #[test]
    fn a_check_is_due_once_a_day() {
        let t = 1_700_000_000;
        assert!(due(None, t));
        assert!(!due(Some(t), t + DAILY - 1));
        assert!(due(Some(t), t + DAILY));
        assert!(due(Some(t), t - 10), "a clock set back does not stop checks for good");
    }
}
