//! Per-frame upkeep: unlock results, auto-lock, clipboard clearing, shortcuts, the check picture.

use crate::screen_lock::ScreenLockWatch;
use crate::ui::App;
use crate::ui::state::{Nav, Screen, Screenshot, ShotArgs};
use crate::vault::{CAPTURE_PROTECTION, CLIPBOARD_CLEAR_SECS, Category, Session, Settings};
use eframe::egui;
use std::sync::atomic::Ordering;
use std::time::Duration;

impl App {
    /// Queue a request from an AI agent through `scrigno mcp`, as the approval window shows it (`--view cli`).
    fn show_cli_request(&mut self, data: &mut crate::vault::VaultData) {
        use crate::cli::hub::{Incoming, PeerInfo, Question};
        let Some(item) = data.items.iter_mut().find(|i| i.category == Category::Login) else {
            return;
        };
        item.cli_access = true;
        let vault = data.vaults.iter().find(|v| v.id == item.vault).map(|v| v.name.clone());
        let reference = crate::cli::reference::Reference {
            vault: vault.unwrap_or_default(),
            item: item.title.clone(),
            field: "password".into(),
        };
        let purpose = "scrigno mcp -- sh -c 'curl -fsS -H \"Authorization: Bearer $TOKEN\" \
                       https://api.github.com/user/repos?per_page=100 | jq -r \".[].full_name\"'    \
                       [in /home/me/code/website]";
        let peer = PeerInfo {
            pid: 4242,
            path: "/usr/local/bin/scrigno".into(),
            session: 1,
            requester_path: "/usr/local/bin/claude".into(),
            requester_exe: Some([7; 32]),
            chain: vec![(4100, "/usr/local/bin/claude".into()), (3900, "/bin/zsh".into())],
            is_scrigno: true,
        };
        let request = Incoming::detached(
            Question {
                refs: vec![reference],
                purpose: purpose.into(),
            },
            peer,
        );
        let _ = self.broker.intake(vec![request], data);
    }

    /// Queue a request from a browser on a site with two logins (`--view browser`).
    fn show_browser_request(&mut self, data: &mut crate::vault::VaultData) {
        use crate::browser::address::Address;
        use crate::browser::protocol::{Question, Want};
        let Some(item) = data.items.iter().find(|i| i.category == Category::Login) else {
            return;
        };
        let Some(page) = item.urls.first().and_then(|u| Address::saved(u)) else {
            return;
        };
        let mut second = item.clone();
        second.id = "second".into();
        second.username = "anna@work.example.com".into();
        data.items.push(second);
        let question = Question {
            page,
            want: vec![Want::Username, Want::Password],
            login: None,
        };
        let browser = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
        let peer = crate::hub::PeerInfo {
            pid: 4242,
            path: "/Applications/Scrigno.app/Contents/MacOS/scrigno".into(),
            session: 1,
            requester_path: browser.into(),
            requester_exe: Some([7; 32]),
            chain: vec![(4100, browser.into())],
            is_scrigno: true,
        };
        let request = crate::hub::Incoming::detached(question, peer);
        let _ = self.browser.broker.intake(vec![request], data);
    }

    /// Sets the window up to show one view of the sample vault in one theme, then close (`--screenshot`).
    pub(super) fn prepare_screenshot(&mut self, ctx: &egui::Context, args: ShotArgs) {
        ctx.set_theme(if args.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut data = crate::demo::sample();
        self.account_hint = data.account_name.clone();
        let first = |c: Category| data.items.iter().find(|i| i.category == c).map(|i| i.id.clone());
        self.screen = Screen::Main;
        self.nav = Nav::All;
        let mut open_menu = false;
        match args.view.as_str() {
            "home" => self.nav = Nav::Home,
            "login" => self.selected = first(Category::Login),
            "security" => self.nav = Nav::Watchtower,
            "ssh" => self.nav = Nav::SshAgent,
            "settings" => self.nav = Nav::Settings,
            "updates" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::General;
            }
            "update" => self.updates.preview(crate::update::Release::sample()),
            "lock" => self.screen = Screen::Lock,
            "newer" => {
                self.screen = Screen::Lock;
                self.newer_vault = true;
            }
            "kit" => self.screen = Screen::EmergencyKit,
            "favorites" => {
                self.nav = Nav::Home;
                self.home_favorites = true;
            }
            "create" => self.screen = Screen::Create,
            "edit" => {
                self.selected = first(Category::Login);
                if let Some(id) = self.selected.clone() {
                    self.session = Some(Session::ephemeral(data.clone()));
                    self.edit_item(&id);
                }
            }
            "issue" => {
                self.selected = data
                    .items
                    .iter()
                    .find(|i| i.password == "ciao1234")
                    .map(|i| i.id.clone());
            }
            "menu" => open_menu = true,
            "approval" => {
                use crate::ssh::agent::{Pending, PendingKind, SignKind, SignRequest};
                self.agent.with(|s| {
                    s.pending.push(Pending {
                        id: 1,
                        kind: PendingKind::Sign(SignRequest {
                            key_title: t!("GitHub - laptop", "GitHub - portatile").into(),
                            fingerprint: "SHA256:uNiQuEfInGeRpRiNtOfThEdEmOkEy0123456789abc".into(),
                            vault: t!("Personal", "Personale").into(),
                            what: SignKind::Login {
                                user: "deploy".into(),
                                host_key: None,
                            },
                            host: None,
                            forwarded: false,
                            always_ask: false,
                            ask_reason: "",
                        }),
                        process: "ssh".into(),
                        process_path: "/usr/bin/ssh".into(),
                        pid: 4242,
                        exe_sha256: Some("9f2b1c0d4e5a67788899aabbccddeeff00112233445566778899aabbccddeeff".into()),
                    })
                });
                self.selected = first(Category::SshKey);
            }
            "cli" => self.show_cli_request(&mut data),
            "browser" => self.show_browser_request(&mut data),
            "browsers" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::Browser;
                data.settings.browser_enabled = true;
            }
            "import" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::Data;
                self.show_import();
            }
            "generator" => self.gen_open = true,
            "new" => self.show_new_item = true,
            // "item", and the default: the list with an SSH key open
            _ => self.selected = first(Category::SshKey),
        }
        self.session = Some(Session::ephemeral(data));
        self.shot = Some(Screenshot {
            path: args.path,
            ppp: args.ppp,
            size: args.size,
            started: std::time::Instant::now(),
            open_menu,
            requested: false,
            done: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        });
    }

    pub(super) fn housekeeping(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        // the daily update check, if turned on (never in the check picture, nor in a window turned away as busy)
        if self.shot.is_none() && self.screen != Screen::Busy {
            self.updates.tick(ctx);
        }
        if !ctx.input(|i| i.focused) {
            self.revealed.clear();
            self.lock_reveal = false;
            self.show_secret_key = false;
        }
        if let Some(rx) = &self.unlocking
            && let Ok(res) = rx.try_recv()
        {
            self.unlocking = None;
            match res {
                Ok(s) => self.after_unlock(s),
                Err(e) => {
                    self.remember_device = false;
                    self.focus_unlock = true;
                    self.lock_error = Some(e);
                }
            }
        }
        // while the window is hidden egui hands us the input of the last frame it showed, which must not count as activity
        let hidden = ctx.input(|i| i.viewport().visible() == Some(false));
        if is_activity(hidden, ctx.input(|i| !i.events.is_empty() || i.pointer.any_down())) {
            self.activity.touch();
        }
        // auto-lock after inactivity
        if self.shot.is_none()
            && let Some(s) = &self.session
            && let Some(secs) = s.data.settings.autolock_secs()
            && self.activity.elapsed() >= Duration::from_secs(secs)
        {
            self.lock();
        }
        // the machine was suspended (lock on wake: the copied-secret timer below already counts the sleep), or the person
        // locked the screen. Both are read on every frame: one from before the vault was opened must not close it
        self.away.slept |= self.sleep.observe().is_some();
        self.away.screen_locked |= self.screen_lock.as_ref().is_some_and(ScreenLockWatch::take);
        let away = self.away.settle(self.unlocking.is_some());
        if self.shot.is_none()
            && let Some(s) = &self.session
            && away.locks(&s.data.settings)
        {
            self.lock();
        }
        self.keep_out_of_captures(ctx);
        // remove a copied secret from the clipboard, if it is still there
        self.store_ssh_activity();
        self.poll_breach();
        self.serve_cli(ctx);
        self.serve_browser(ctx);
        self.backup_if_due(false);
        let due = self
            .copied
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(CLIPBOARD_CLEAR_SECS));
        let clear = self.session.as_ref().is_none_or(|s| s.data.settings.clear_clipboard);
        if due && clear {
            self.clear_clipboard_if_ours();
        }
        if let Some((_, at)) = &self.toast
            && at.elapsed() > Duration::from_secs(4)
        {
            self.toast = None;
        }
        let (lock, find, new, settings) = if hidden {
            (false, false, false, false)
        } else {
            ctx.input(|i| {
                (
                    i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::L),
                    i.modifiers.command && i.key_pressed(egui::Key::F),
                    i.modifiers.command && i.key_pressed(egui::Key::N),
                    i.modifiers.command && i.key_pressed(egui::Key::Comma),
                )
            })
        };
        if self.session.is_some() && self.screen == Screen::Main {
            // the lock shortcut works everywhere; the others wait while a window asks for a decision
            let asking = self.modal_open()
                || self.agent.with(|s| !s.pending.is_empty())
                || self.broker.is_waiting()
                || self.browser.broker.is_waiting();
            if lock {
                self.lock();
            } else if !asking {
                if find {
                    self.focus_search = true;
                }
                if new {
                    self.show_new_item = true;
                }
                if settings && self.leave_draft() {
                    self.nav = Nav::Settings;
                    self.selected = None;
                }
            }
        }
        // bring the window forward when SSH asks for something
        let pending = self.agent.with(|s| s.pending.len());
        if pending > self.last_pending && self.shot.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Critical,
            ));
        }
        self.last_pending = pending;
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    /// Tell the system whether the window may appear in screen captures, when that changes.
    fn keep_out_of_captures(&mut self, ctx: &egui::Context) {
        let hide = hidden_from_capture(self.session.as_ref().map(|s| &s.data.settings));
        if CAPTURE_PROTECTION && self.shot.is_none() && self.capture_hidden != Some(hide) {
            ctx.send_viewport_cmd(egui::ViewportCommand::ContentProtected(hide));
            self.capture_hidden = Some(hide);
        }
    }

    pub(super) fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        ctx.request_repaint();
        if shot.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // another scale than the screen's: zoom, and size the window so the picture keeps its size in points
        if let (Some(target), Some(native)) = (shot.ppp, ctx.native_pixels_per_point())
            && (ctx.pixels_per_point() - target).abs() > 0.001
        {
            ctx.set_zoom_factor(target / native);
            let inner = egui::Vec2::from(shot.size) * target / native;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(inner));
        }
        if self.frame >= 120 && shot.started.elapsed() >= std::time::Duration::from_millis(1500) && !shot.requested {
            shot.requested = true;
            let path = shot.path.clone();
            let done = shot.done.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.resolution();
                let buf = img.as_raw().to_vec();
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, buf)
                    && let Err(e) = im.save(&path)
                {
                    eprintln!("screenshot: {e}");
                }
                done.store(true, Ordering::SeqCst);
            });
        }
    }
}

/// Whether input counts as the person being there. Not while the window is hidden: the input egui reports then is a
/// stale copy of the last frame shown, and counting it would keep resetting the idle timer of a window nobody sees.
fn is_activity(hidden: bool, input_happened: bool) -> bool {
    !hidden && input_happened
}

/// Signs that the person left the computer, not acted on yet.
#[derive(Default)]
pub(super) struct Away {
    slept: bool,
    screen_locked: bool,
}

impl Away {
    /// What to act on now. While a vault is being opened (it takes a moment, on another thread) nothing can be locked and
    /// its settings are unknown, so the signs wait for it; otherwise the vault would open behind the locked screen.
    fn settle(&mut self, unlocking: bool) -> Away {
        if unlocking {
            Away::default()
        } else {
            std::mem::take(self)
        }
    }

    /// Whether an open vault locks: each sign has its own setting.
    fn locks(&self, settings: &Settings) -> bool {
        (self.slept && settings.lock_on_sleep) || (self.screen_locked && settings.lock_with_screen)
    }
}

/// Whether the window is kept out of screen captures. With no vault open there is no setting to read, and the window may
/// be asking for the password: hidden.
fn hidden_from_capture(settings: Option<&Settings>) -> bool {
    settings.is_none_or(|s| s.hide_from_capture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_and_the_screen_lock_each_follow_their_own_setting() {
        let locks = |settings: &Settings, slept, screen_locked| Away { slept, screen_locked }.locks(settings);
        let mut settings = Settings::default();
        assert!(!locks(&settings, false, false));
        assert!(locks(&settings, true, false));
        assert!(locks(&settings, false, true));
        settings.lock_with_screen = false;
        assert!(!locks(&settings, false, true));
        assert!(locks(&settings, true, true));
        settings.lock_on_sleep = false;
        assert!(!locks(&settings, true, true));
        settings.lock_with_screen = true;
        assert!(!locks(&settings, true, false));
    }

    #[test]
    fn a_screen_locked_while_the_vault_opens_locks_it_as_soon_as_it_is_open() {
        let settings = Settings::default();
        let mut away = Away {
            screen_locked: true,
            ..Away::default()
        };
        assert!(!away.settle(true).locks(&settings), "nothing to lock yet");
        assert!(!away.settle(true).locks(&settings));
        assert!(away.settle(false).locks(&settings), "the vault has just opened");
        assert!(!away.settle(false).locks(&settings), "acted on once");
    }

    #[test]
    fn captures_show_the_window_only_when_an_open_vault_allows_it() {
        let mut settings = Settings::default();
        assert!(hidden_from_capture(None), "the unlock screen");
        assert!(hidden_from_capture(Some(&settings)));
        settings.hide_from_capture = false;
        assert!(!hidden_from_capture(Some(&settings)));
        assert!(hidden_from_capture(None), "locked again");
    }

    #[test]
    fn stale_input_from_a_hidden_window_is_not_activity() {
        assert!(is_activity(false, true));
        assert!(!is_activity(false, false));
        assert!(
            !is_activity(true, true),
            "a hidden window must still be able to idle-lock"
        );
        assert!(!is_activity(true, false));
    }

    #[test]
    fn upkeep_runs_in_logic_so_it_goes_on_while_the_window_is_hidden() {
        // eframe runs no `ui` pass for a hidden window, only `logic`; if housekeeping moved back into `ui`, the idle
        // lock, the lock on wake and the clipboard timer would stop whenever the window is covered or minimised
        let source = include_str!("mod.rs");
        let logic = source.split("fn logic(").nth(1).expect("App::logic exists");
        let logic_body = logic.split("fn on_exit").next().unwrap();
        assert!(
            logic_body.contains("self.housekeeping("),
            "housekeeping must run from logic"
        );
        let ui_body = source
            .split("fn ui(")
            .nth(1)
            .unwrap()
            .split("fn logic(")
            .next()
            .unwrap();
        assert!(
            !ui_body.contains("housekeeping"),
            "housekeeping must not depend on the window being drawn"
        );
    }
}
