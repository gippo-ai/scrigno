//! The command line's side of the window: starting and stopping the socket, feeding requests to the broker,
//! and keeping the log of what was asked.

use crate::cli::broker::Grant;
use crate::cli::protocol::Code;
use crate::ui::App;
use crate::vault::{ACTIVITY_KEEP, ActivityEntry};
use eframe::egui;

impl App {
    /// Start or stop the socket to match the settings, and tell it whether the vault is open.
    pub(super) fn sync_cli(&mut self) {
        if self.shot.is_some() {
            return;
        }
        match self.session.as_ref() {
            Some(s) => {
                // an older-than-seen vault is not served until the person has accepted it
                self.cli.set_unlocked(s.rollback.is_none());
                self.cli_enabled = s.data.settings.cli_enabled;
            }
            // locked: keep listening if it was on, so a script is told "locked" rather than "not running"
            None => self.cli.set_unlocked(false),
        }
        if self.cli_enabled && !self.cli.is_running() {
            self.cli.start_at(crate::cli::socket_path());
        } else if !self.cli_enabled && self.cli.is_running() {
            self.cli.stop();
        }
    }

    /// Once per frame: take new requests, let the broker answer or queue them, and call the person's attention.
    pub(super) fn serve_cli(&mut self, ctx: &egui::Context) {
        if self.shot.is_some() {
            return;
        }
        let incoming = self.cli.take_incoming();
        let mut lines = match self.session.as_ref().filter(|s| s.rollback.is_none()) {
            Some(s) => self.broker.intake(incoming, &s.data),
            None => {
                for request in incoming {
                    request.fail(Code::Locked, t!("Scrigno is locked", "Scrigno è bloccato"));
                }
                vec![]
            }
        };
        lines.extend(self.broker.expire());
        self.store_cli_activity(lines);
        let waiting = self.broker.is_waiting();
        if waiting && !self.cli_waiting_seen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Critical,
            ));
        }
        self.cli_waiting_seen = waiting;
    }

    /// The person's answer to the request on screen.
    pub(super) fn cli_decide(&mut self, grant: Option<Grant>) {
        let lines = self.broker.decide(grant);
        self.store_cli_activity(lines);
    }

    /// Write log lines into the vault, sealed with everything else.
    fn store_cli_activity(&mut self, lines: Vec<ActivityEntry>) {
        if lines.is_empty() {
            return;
        }
        let Some(s) = self.session.as_mut().filter(|s| s.persist && s.rollback.is_none()) else {
            return;
        };
        s.data.cli_activity.extend(lines);
        let excess = s.data.cli_activity.len().saturating_sub(ACTIVITY_KEEP);
        s.data.cli_activity.drain(..excess);
        if let Err(e) = s.save() {
            self.toast(tf!(
                "Command-line log not saved: {e}",
                "Registro della riga di comando non salvato: {e}"
            ));
        }
    }
}
