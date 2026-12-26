//! The browser's side of the window: starting and stopping the endpoint, feeding requests to the broker, keeping the log
//! of what was asked, and connecting browsers.

use crate::browser::broker::Broker;
use crate::browser::connect::{Found, Places};
use crate::browser::protocol::Browser;
use crate::browser::{bundle, endpoint};
use crate::hub::Hub;
use crate::hub::wire::Code;
use crate::ui::App;
use crate::ui::widgets::PromptClock;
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
    /// Whether it was switched on the last time the vault was open.
    enabled: bool,
    waiting_seen: bool,
    found: Option<(Instant, Vec<Found>)>,
    /// What went wrong connecting a browser or writing the extension.
    pub trouble: Option<String>,
}

impl BrowserUi {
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
            ui.broker.lock();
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
            Some(s) => ui.broker.intake(incoming, &s.data),
            None => {
                for request in incoming {
                    request.fail(Code::Locked, "");
                }
                vec![]
            }
        };
        lines.extend(ui.broker.expire());
        let waiting = ui.broker.is_waiting();
        if waiting && !ui.waiting_seen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Critical,
            ));
        }
        ui.waiting_seen = waiting;
        self.store_browser_activity(lines);
    }

    /// The person's answer to the request on screen: the login to fill in, or `None` to refuse.
    pub(super) fn browser_decide(&mut self, login: Option<&str>) {
        let Some(s) = self.session.as_ref() else { return };
        let lines = self.browser.broker.decide(login, &s.data);
        self.browser.picked = None;
        self.store_browser_activity(lines);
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
        }
    }
}
