//! What the window does to the session, the agent and the clipboard.

use crate::generator;
use crate::idle::Activity;
use crate::ssh::agent;
use crate::ui::state::{Nav, Screen};
use crate::ui::{App, clipboard};
use crate::vault::{
    ACTIVITY_KEEP, CLIPBOARD_CLEAR_SECS, Item, Session, VaultData, device_key_location, device_secret_key,
    forget_device_key, stored_account_name,
};
use eframe::egui;
use std::time::Instant;
use zeroize::Zeroizing;

impl App {
    pub(super) fn save(&mut self) {
        if let Some(s) = self.session.as_mut()
            && let Err(e) = s.save()
        {
            self.toast(tf!("Could not save: {e}", "Salvataggio non riuscito: {e}"));
        }
        self.sync_agent();
        self.sync_cli();
    }

    pub(super) fn sync_agent(&mut self) {
        if self.shot.is_some() {
            return;
        }
        // an older-than-seen vault must not feed the agent until the person has accepted it
        let Some(s) = self.session.as_ref().filter(|s| s.rollback.is_none()) else {
            self.agent.set_unlocked(false, vec![]);
            return;
        };
        if s.data.settings.ssh_agent_enabled {
            agent::ensure_config(&s.data);
            self.agent.start();
            let stored: Vec<_> = s.data.ssh_activity.clone();
            self.agent
                .set_unlocked(true, agent::select_keys(&s.data, &agent::read_config(&s.data)));
            self.agent.seed_activity(&stored);
        } else {
            self.agent.stop();
            self.agent.set_unlocked(true, vec![]);
        }
    }

    pub(super) fn lock(&mut self) {
        // the session is about to go: a last backup of what changed
        self.backup_if_due(true);
        self.clear_breach();
        // a copied secret does not outlive the vault: clear it now, not at the end of its 90 seconds
        if self.session.as_ref().is_none_or(|s| s.data.settings.clear_clipboard) {
            self.clear_clipboard_if_ours();
        }
        self.session = None;
        self.review_cache = None;
        // everything on screen or typed that belongs to the open vault: windows with keys and shares, half-typed passwords
        self.recovery_ui = None;
        self.restore_ui = None;
        self.cp_current.clear();
        self.cp_new.clear();
        self.cp_new2.clear();
        self.sk_input.clear();
        self.use_other_sk = false;
        self.create_pw.clear();
        self.create_pw2.clear();
        self.create_confirm_replace = false;
        self.gen_value.clear();
        self.git_snippet_for = None;
        self.toast = None;
        self.revealed_for = None;
        self.draft = None;
        self.selected = None;
        self.revealed.clear();
        self.pw_input.clear();
        self.export = None;
        self.gen_open = false;
        self.show_new_item = false;
        self.show_new_vault = false;
        self.confirm_delete = None;
        self.show_secret_key = false;
        self.lock_reveal = false;
        self.screen = Screen::Lock;
        self.account_hint = stored_account_name().unwrap_or_default();
        self.agent.set_unlocked(false, vec![]);
        self.broker.lock();
        self.sync_cli();
        self.refresh_device_key();
    }

    /// Re-read what this device remembers about the Secret Key.
    pub(super) fn refresh_device_key(&mut self) {
        self.device_sk = device_secret_key();
        self.device_loc = device_key_location();
    }

    /// Make this device forget the Secret Key: the next unlock asks for it.
    pub(super) fn forget_device(&mut self) {
        forget_device_key();
        self.refresh_device_key();
        self.remember_device = false;
        self.toast(t!(
            "Secret Key forgotten on this device",
            "Secret Key dimenticata su questo dispositivo"
        ));
    }

    pub(super) fn after_unlock(&mut self, s: Session) {
        self.gen_settings = s.data.settings.generator.clone();
        self.approve_duration = s.data.settings.approval_duration;
        self.approve_all_apps = false;
        self.agent
            .set_policy(s.data.settings.approval_model, s.data.settings.allow_sha1_rsa);
        self.use_other_sk = false;
        self.session = Some(s);
        self.screen = Screen::Main;
        self.nav = Nav::Home;
        self.pw_input.clear();
        self.sk_input.clear();
        self.lock_reveal = false;
        self.lock_error = None;
        self.activity.touch();
        self.refresh_device_key();
        self.regenerate();
        self.sync_agent();
        self.sync_cli();
    }

    /// Closes the edit in progress before going somewhere else. An edit with changes stays open, so a click elsewhere
    /// never throws away what was typed: the person is asked to save or cancel it, and the move does not happen.
    pub(super) fn leave_draft(&mut self) -> bool {
        match &self.draft {
            Some(d) if d.has_changes() => {
                self.toast(t!(
                    "Save or cancel your changes before leaving",
                    "Salva o annulla le modifiche prima di uscire"
                ));
                false
            }
            _ => {
                self.draft = None;
                true
            }
        }
    }

    pub(super) fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub(super) fn copy(&mut self, ctx: &egui::Context, text: &str, what: &str) {
        // whether the secret really went to a clipboard that is marked sensitive, and that Scrigno can clear later
        let protected = match self.clipboard.as_mut() {
            Some(c) => clipboard::set_secret(c, text).is_ok(),
            None => {
                ctx.copy_text(text.to_string());
                false
            }
        };
        let clear = self
            .session
            .as_ref()
            .map(|s| s.data.settings.clear_clipboard)
            .unwrap_or(true);
        if !protected {
            // nothing to clear later, and nothing told the system to keep it out of clipboard history
            self.toast(tf!(
                "Copied: {what}. Scrigno cannot protect or clear the clipboard on this system: paste it, then clear it yourself",
                "Copiato: {what}. Scrigno non può proteggere né ripulire gli appunti su questo sistema: incollalo e svuotali tu"
            ));
            return;
        }
        self.copied = Some((Zeroizing::new(text.to_string()), Activity::now()));
        if clear {
            self.toast(tf!(
                "Copied: {what} · cleared from the clipboard in {CLIPBOARD_CLEAR_SECS} s",
                "Copiato: {what} · rimosso dagli appunti tra {CLIPBOARD_CLEAR_SECS} s"
            ));
        } else {
            self.toast(tf!("Copied: {what}", "Copiato: {what}"));
        }
    }

    /// Write the agent's new activity lines into the vault (they are sealed and counted with the rest).
    pub(super) fn store_ssh_activity(&mut self) {
        if !self.agent.has_unsaved_activity() {
            return;
        }
        // locked, or waiting for the person to accept an older vault: keep them for later
        let Some(s) = self.session.as_mut().filter(|s| s.rollback.is_none() && s.persist) else {
            return;
        };
        let fresh = self.agent.take_unsaved_activity();
        let before = s.data.ssh_activity.clone();
        s.data.ssh_activity.extend(fresh.iter().cloned());
        let excess = s.data.ssh_activity.len().saturating_sub(ACTIVITY_KEEP);
        s.data.ssh_activity.drain(..excess);
        if let Err(e) = s.save() {
            // undo, so nothing is lost and the next attempt writes the same lines
            s.data.ssh_activity = before;
            self.agent.restore_unsaved_activity(fresh);
            self.toast(tf!("SSH log not saved: {e}", "Registro SSH non salvato: {e}"));
        }
    }

    /// At quit: take a copied secret off the clipboard if clearing is on (macOS keeps the pasteboard after we exit).
    pub(super) fn clear_clipboard_on_exit(&mut self) {
        if self.session.as_ref().is_none_or(|s| s.data.settings.clear_clipboard) {
            self.clear_clipboard_if_ours();
        }
    }

    /// Take a copied secret off the clipboard, if the clipboard still holds it, and forget it.
    pub(super) fn clear_clipboard_if_ours(&mut self) {
        if let Some((text, _)) = self.copied.take()
            && let Some(c) = self.clipboard.as_mut()
            && c.get_text().ok().as_deref() == Some(text.as_str())
        {
            let _ = c.set_text(String::new());
        }
    }

    pub(super) fn regenerate(&mut self) {
        let (v, b) = generator::generate(&self.gen_settings);
        self.gen_value = v;
        self.gen_bits = b;
    }

    pub(super) fn data(&self) -> Option<&VaultData> {
        self.session.as_ref().map(|s| &s.data)
    }

    pub(super) fn item(&self, id: &str) -> Option<&Item> {
        self.data()?.items.iter().find(|i| i.id == id)
    }

    pub(super) fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.session.as_mut()?.data.items.iter_mut().find(|i| i.id == id)
    }
}
