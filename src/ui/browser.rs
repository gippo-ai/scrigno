//! The browser's side of the window: starting and stopping the endpoint, feeding requests to the broker, keeping the log
//! of what was asked, and connecting browsers.

use crate::browser::broker::Broker;
use crate::browser::connect::{Found, Places};
use crate::browser::details::{self, Filling};
use crate::browser::passkeys::{Choice, Passkeys};
use crate::browser::protocol::Browser;
use crate::browser::saving::{self, Saving};
use crate::browser::{bundle, endpoint};
use crate::hub::Hub;
use crate::hub::wire::Code;
use crate::ui::App;
use crate::ui::widgets::PromptClock;
use crate::ui::windows::{DetailsWindow, PasskeyWindow, SaveWindow};
use crate::vault::{ACTIVITY_KEEP, ActivityEntry, data_dir};
use eframe::egui;
use std::time::{Duration, Instant};

/// How long the list of browsers in the settings is good for.
const LOOK_EVERY: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct BrowserUi {
    pub hub: Hub<Browser>,
    pub broker: Broker,
    pub prompt_since: PromptClock,
    /// The login picked in the approval window, and the request it was picked for.
    pub picked: Option<(u64, String)>,
    pub passkeys: Passkeys,
    pub passkey_window: PasskeyWindow,
    pub saving: Saving,
    pub save_window: SaveWindow,
    pub details: Filling,
    pub details_window: DetailsWindow,
    /// Whether it was switched on the last time the vault was open.
    enabled: bool,
    bell: crate::foreground::Bell,
    found: Option<(Instant, Vec<Found>)>,
    /// What went wrong connecting a browser or writing the extension.
    pub trouble: Option<String>,
}

impl BrowserUi {
    /// Whether the person is being asked about anything.
    pub fn is_waiting(&self) -> bool {
        self.asks_before_details() || self.details.is_waiting()
    }

    /// Whether a window comes before the one for a card or a person's details.
    pub fn asks_before_details(&self) -> bool {
        self.broker.is_waiting() || self.passkeys.is_waiting() || self.saving.is_waiting()
    }

    /// The vault was locked, or the browser switched off: nothing is waited for any more.
    pub fn lock(&mut self) {
        self.broker.lock();
        self.passkeys.lock();
        self.passkey_window.clear();
        self.saving.lock();
        self.save_window = SaveWindow::default();
        self.details.lock();
        self.details_window = DetailsWindow::default();
    }

    /// The browsers on this computer, looked up again now and then while the settings are open.
    pub fn found(&mut self) -> Vec<Found> {
        if let Some((at, list)) = &self.found
            && at.elapsed() < LOOK_EVERY
        {
            return list.clone();
        }
        let list = Places::here().map(|p| p.browsers()).unwrap_or_default();
        self.found = Some((Instant::now(), list.clone()));
        list
    }

    /// Connect or disconnect a browser.
    pub fn connect(&mut self, name: &str, on: bool) {
        self.found = None;
        self.trouble = None;
        let Some(places) = Places::here() else { return };
        if let Err(e) = places.set(name, on) {
            self.trouble = Some(format!("{name}: {e}"));
        }
    }

    /// Put this version's extension in its folder, and point browsers at this program if it was moved.
    fn prepare(&mut self) {
        if let Err(e) = bundle::write(&bundle::dir(&data_dir())) {
            self.trouble = Some(tf!(
                "The extension could not be written: {e}",
                "Impossibile scrivere l'estensione: {e}"
            ));
        }
        // a program run on another data directory is a trial: it must not take over the person's own browsers
        if std::env::var_os("SCRIGNO_HOME").is_none()
            && let Some(places) = Places::here()
        {
            places.follow_a_move();
        }
    }
}

impl App {
    /// Start or stop the endpoint to match the settings, and tell it whether the vault is open.
    pub(super) fn sync_browser(&mut self) {
        if self.shot.is_some() {
            return;
        }
        let ui = &mut self.browser;
        match self.session.as_ref() {
            Some(s) => {
                // an older-than-seen vault is not served until the person has accepted it
                ui.hub.set_unlocked(s.rollback.is_none());
                ui.enabled = s.data.settings.browser_enabled;
            }
            // locked: keep listening if it was on, so the extension can say "locked"
            None => ui.hub.set_unlocked(false),
        }
        if ui.enabled && !ui.hub.is_running() {
            ui.prepare();
            ui.hub.start_at(endpoint());
        } else if !ui.enabled && ui.hub.is_running() {
            ui.hub.stop();
            ui.lock();
        }
    }

    /// Once per frame: take new requests, let the broker answer or queue them, and call the person's attention.
    pub(super) fn serve_browser(&mut self, ctx: &egui::Context) {
        if self.shot.is_some() {
            return;
        }
        let ui = &mut self.browser;
        let incoming = ui.hub.take_incoming();
        let mut lines = match self.session.as_ref().filter(|s| s.rollback.is_none()) {
            Some(s) => {
                let (saves, others): (Vec<_>, Vec<_>) = incoming.into_iter().partition(|r| r.question.keep.is_some());
                let (details, others): (Vec<_>, Vec<_>) =
                    others.into_iter().partition(|r| r.question.details.is_some());
                let (passkeys, logins) = others.into_iter().partition(|r| r.question.passkey.is_some());
                let mut lines = ui.broker.intake(logins, &s.data);
                lines.extend(ui.saving.intake(saves, &s.data));
                lines.extend(ui.passkeys.intake(passkeys, &s.data));
                lines.extend(ui.details.intake(details, &s.data));
                lines
            }
            None => {
                for request in incoming {
                    request.fail(Code::Locked, "");
                }
                vec![]
            }
        };
        lines.extend(ui.broker.expire());
        lines.extend(ui.passkeys.expire());
        lines.extend(ui.saving.expire());
        lines.extend(ui.details.expire());
        // a password typed for a request that is gone must not stay in memory
        if ui.passkeys.front().map(|p| p.serial) != Some(ui.passkey_window.serial()) {
            ui.passkey_window.clear();
        }
        // in the order of the windows
        let asked = ui.broker.front().map(|p| p.serial);
        let asked = asked.or_else(|| ui.passkeys.front().map(|p| p.serial));
        let asked = asked.or_else(|| ui.saving.front().map(|p| p.serial));
        let on_screen = asked.or_else(|| ui.details.front().map(|p| p.serial));
        if ui.bell.rings(on_screen) {
            self.come_forward(ctx);
        }
        self.store_browser_activity(lines);
    }

    /// The person's answer to the request on screen: the login to fill in, or `None` to refuse.
    pub(super) fn browser_decide(&mut self, login: Option<&str>) {
        let Some(s) = self.session.as_ref() else { return };
        let lines = self.browser.broker.decide(login, &s.data);
        self.browser.picked = None;
        self.store_browser_activity(lines);
    }

    /// The person's answer to the request for a card or their details on screen.
    pub(super) fn details_decide(&mut self, choice: details::Choice) {
        let Some(s) = self.session.as_ref() else { return };
        let lines = self.browser.details.decide(choice, &s.data);
        self.browser.details_window = DetailsWindow::default();
        self.store_browser_activity(lines);
    }

    /// The person's answer to the passkey request on screen.
    pub(super) fn passkey_decide(&mut self, choice: Choice) {
        let Some(s) = self.session.as_mut() else { return };
        let done = self.browser.passkeys.decide(choice, s);
        self.browser.passkey_window.clear();
        self.store_browser_activity(done.lines);
        if let Some(e) = done.trouble {
            self.foreground.stay();
            self.toast(tf!("Passkey not used: {e}", "Passkey non usata: {e}"));
        }
    }

    /// The person's answer to the login to save, or to make a password for.
    pub(super) fn save_decide(&mut self, choice: saving::Choice) {
        let Some(s) = self.session.as_mut() else { return };
        let done = self.browser.saving.decide(choice, s);
        self.browser.save_window = SaveWindow::default();
        self.store_browser_activity(done.lines);
        if let Some(e) = done.trouble {
            self.foreground.stay();
            self.toast(tf!("Login not saved: {e}", "Login non salvato: {e}"));
            self.offer_merge();
        }
    }

    /// Write log lines into the vault, sealed with everything else.
    fn store_browser_activity(&mut self, lines: Vec<ActivityEntry>) {
        if lines.is_empty() {
            return;
        }
        let Some(s) = self.session.as_mut().filter(|s| s.persist && s.rollback.is_none()) else {
            return;
        };
        s.data.browser_activity.extend(lines);
        let excess = s.data.browser_activity.len().saturating_sub(ACTIVITY_KEEP);
        s.data.browser_activity.drain(..excess);
        if let Err(e) = s.save() {
            self.toast(tf!(
                "Browser log not saved: {e}",
                "Registro del browser non salvato: {e}"
            ));
            self.offer_merge();
        }
    }
}
