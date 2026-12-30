//! The window: owns the application state and hands each frame to the current screen.
//!
//! - `state`, `theme`, `widgets`: view state types, palette, shared drawing helpers
//! - `actions`, `items`, `lifecycle`: what the window does (session, clipboard, drafts, per-frame upkeep)
//! - `screens`: lock, create account, emergency kit, and the main three-column screen
//! - `detail`: the selected item, shown or being edited
//! - `pages`: full pages (Watchtower, SSH agent, settings)
//! - `windows`: pop-up windows

mod actions;
mod appearance;
mod attach;
mod backup;
mod brand;
mod breach;
mod browser;
mod check_picture;
mod cli;
mod clipboard;
mod detail;
mod icons;
mod import;
mod items;
mod lifecycle;
mod merge;
mod pages;
mod paint;
mod quick;
mod review;
mod screens;
mod secret;
mod state;
mod theme;
mod updates;
mod vector;
mod widgets;
pub(crate) mod windows;

use crate::cli::broker::{Broker, Grant};
use crate::cli::hub::Hub;
use crate::generator::GeneratorSettings;
use crate::idle::{Activity, SleepWatch};
use crate::screen_lock::ScreenLockWatch;
use crate::ssh::agent::Agent;
use crate::vault::{ApprovalDuration, Location, Session, stored_account_name, vault_exists};
pub use brand::window_icon;
use eframe::egui::{self, CornerRadius, Margin, RichText};
use secret::SecretText;
pub use state::ShotArgs;
use state::{Draft, ExportState, GenTarget, Nav, RecoveryUi, RestoreUi, Screen, Screenshot, Sort};
use std::collections::HashSet;
use std::sync::mpsc::Receiver;
use std::time::Instant;
use zeroize::Zeroizing;

pub struct App {
    brand: brand::Brand,
    /// The sidebar is a rail of icons (a small window).
    sidebar_rail: bool,
    /// The master password on the lock screen is shown in clear (never kept: cleared at lock and unlock).
    lock_reveal: bool,
    appearance: appearance::Appearance,
    screen: Screen,
    session: Option<Session>,
    // lock screen
    pw_input: SecretText,
    sk_input: SecretText,
    remember_device: bool,
    device_loc: Option<Location>,
    /// The vault on disk is one only a later version can open.
    newer_vault: bool,
    account_hint: String,
    lock_error: Option<String>,
    focus_unlock: bool,
    unlocking: Option<Receiver<Result<Session, String>>>,
    // create account
    create_name: String,
    create_pw: SecretText,
    create_pw2: SecretText,
    create_error: Option<String>,
    kit_saved: bool,
    kit_message: Option<String>,
    // main
    nav: Nav,
    search: String,
    focus_search: bool,
    home_favorites: bool,
    sort: Sort,
    selected: Option<String>,
    draft: Option<Draft>,
    revealed: HashSet<String>,
    show_new_item: bool,
    show_new_vault: bool,
    new_vault_name: String,
    confirm_delete: Option<state::Doomed>,
    attaching: Option<attach::Waiting>,
    export: Option<ExportState>,
    git_snippet_for: Option<String>,
    // generator window
    gen_open: bool,
    gen_settings: GeneratorSettings,
    gen_value: String,
    gen_bits: f32,
    gen_target: GenTarget,
    // offline breach check
    breach_rx: Option<Receiver<Result<crate::breach::Outcome, String>>>,
    breach_result: Option<Result<breach::BreachResult, String>>,
    // backups
    backup_rev: Option<u64>,
    backup_last: Option<crate::idle::Activity>,
    backup_msg: Option<(bool, String)>,
    backup_list: Vec<crate::vault::backup::BackupFile>,
    backup_list_at: Option<Instant>,
    backup_confirm_delete: bool,
    restore_ui: Option<RestoreUi>,
    merge: merge::MergeUi,
    // recovery of the Secret Key
    recovery_ui: Option<RecoveryUi>,
    // a prompt's buttons work only once it has been in front for a moment
    ssh_prompt_since: widgets::PromptClock,
    cli_prompt_since: widgets::PromptClock,
    // one window per data directory
    data_dir_lock: Option<crate::vault::lock::DataDirLock>,
    create_confirm_replace: bool,
    use_other_sk: bool,
    revealed_for: Option<String>,
    review_cache: Option<(review::ReviewKey, crate::watchtower::Report)>,
    // command line
    cli: Hub,
    broker: Broker,
    cli_grant: Grant,
    /// Whether the command line was switched on the last time the vault was open.
    cli_enabled: bool,
    cli_bell: crate::foreground::Bell,
    /// The place of the program that was in front when a request came.
    foreground: crate::foreground::Foreground,
    // filling in the browser
    browser: browser::BrowserUi,
    // ssh agent
    agent: Agent,
    agent_config_text: String,
    agent_config_msg: Option<(bool, String)>,
    approve_duration: ApprovalDuration,
    approve_all_apps: bool,
    ssh_bell: crate::foreground::Bell,
    // settings page
    cp_current: SecretText,
    cp_new: SecretText,
    cp_new2: SecretText,
    cp_msg: Option<(bool, String)>,
    show_secret_key: bool,
    confirm_forget: bool,
    settings_tab: state::SettingsTab,
    import: import::ImportUi,
    // housekeeping
    clipboard: Option<arboard::Clipboard>,
    copied: Option<(Zeroizing<String>, Activity)>,
    toast: Option<(String, Instant)>,
    activity: Activity,
    sleep: SleepWatch,
    /// Watches the screen being locked (not running in the check picture, nor in a window turned away as busy).
    screen_lock: Option<ScreenLockWatch>,
    /// Signs that the person left, kept while a vault is being opened.
    away: lifecycle::Away,
    /// What the system was last told about keeping the window out of screen captures.
    capture_hidden: Option<bool>,
    frame: u64,
    shot: Option<Screenshot>,
    /// New versions: the daily check if turned on, and the window that offers one.
    updates: updates::Updates,
    /// The small search over other programs.
    quick: quick::Quick,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<ShotArgs>) -> Self {
        theme::setup_style(&cc.egui_ctx);
        let agent = Agent::default();
        let ctx = cc.egui_ctx.clone();
        agent.set_repaint_hook(move || ctx.request_repaint());
        let cli = Hub::default();
        let ctx = cc.egui_ctx.clone();
        cli.set_repaint_hook(move || ctx.request_repaint());
        let browser = browser::BrowserUi::default();
        let ctx = cc.egui_ctx.clone();
        browser.hub.set_repaint_hook(move || ctx.request_repaint());
        let exists = vault_exists();
        let appearance = appearance::load();
        cc.egui_ctx.set_theme(appearance.preference());
        let mut app = App {
            brand: brand::Brand::load(),
            sidebar_rail: false,
            lock_reveal: false,
            appearance,
            screen: if exists { Screen::Lock } else { Screen::Create },
            session: None,
            pw_input: SecretText::new(),
            sk_input: SecretText::new(),
            remember_device: false,
            device_loc: None,
            newer_vault: false,
            account_hint: stored_account_name().unwrap_or_default(),
            lock_error: None,
            focus_unlock: false,
            unlocking: None,
            create_name: String::new(),
            create_pw: SecretText::new(),
            create_pw2: SecretText::new(),
            create_error: None,
            kit_saved: false,
            kit_message: None,
            nav: Nav::Home,
            search: String::new(),
            focus_search: false,
            home_favorites: false,
            sort: Sort::Title,
            selected: None,
            draft: None,
            revealed: HashSet::new(),
            show_new_item: false,
            show_new_vault: false,
            new_vault_name: String::new(),
            confirm_delete: None,
            attaching: None,
            export: None,
            git_snippet_for: None,
            gen_open: false,
            gen_settings: GeneratorSettings::default(),
            gen_value: String::new(),
            gen_bits: 0.0,
            gen_target: GenTarget::None,
            breach_rx: None,
            breach_result: None,
            backup_rev: None,
            backup_last: None,
            backup_msg: None,
            backup_list: Vec::new(),
            backup_list_at: None,
            backup_confirm_delete: false,
            restore_ui: None,
            merge: Default::default(),
            recovery_ui: None,
            ssh_prompt_since: None,
            cli_prompt_since: None,
            data_dir_lock: None,
            create_confirm_replace: false,
            use_other_sk: false,
            revealed_for: None,
            review_cache: None,
            cli,
            browser,
            broker: Broker::default(),
            cli_grant: Grant::Once,
            cli_enabled: false,
            cli_bell: Default::default(),
            foreground: crate::foreground::Foreground::new(),
            agent,
            agent_config_text: String::new(),
            agent_config_msg: None,
            approve_duration: ApprovalDuration::UntilLock,
            approve_all_apps: false,
            ssh_bell: Default::default(),
            cp_current: SecretText::new(),
            cp_new: SecretText::new(),
            cp_new2: SecretText::new(),
            cp_msg: None,
            show_secret_key: false,
            confirm_forget: false,
            settings_tab: state::SettingsTab::default(),
            import: Default::default(),
            clipboard: None,
            copied: None,
            toast: None,
            activity: Activity::now(),
            sleep: SleepWatch::new(),
            screen_lock: None,
            away: lifecycle::Away::default(),
            capture_hidden: None,
            frame: 0,
            shot: None,
            updates: updates::Updates::load(),
            quick: quick::Quick::load(),
        };
        if let Some(args) = screenshot {
            app.prepare_screenshot(&cc.egui_ctx, args);
        } else {
            app.clipboard = arboard::Clipboard::new().ok();
            // a second window on the same vault would silently overwrite what the first one saves
            // after an update the old program may still be closing: give it a moment to let go
            let dir = crate::vault::data_dir();
            let lock = if std::env::args_os().any(|a| a == crate::update::AFTER_UPDATE) {
                crate::vault::lock::acquire_waiting(&dir, std::time::Duration::from_secs(20))
            } else {
                crate::vault::lock::acquire(&dir)
            };
            match lock {
                Ok(lock) => app.data_dir_lock = Some(lock),
                Err(crate::vault::lock::LockError::Held) => app.screen = Screen::Busy,
                Err(crate::vault::lock::LockError::Io(e)) => app.toast(tf!(
                    "Could not lock the data folder: {e}",
                    "Impossibile prendere il blocco della cartella dei dati: {e}"
                )),
            }
            app.refresh_device_key();
            if app.screen != Screen::Busy {
                app.quick.apply(&cc.egui_ctx);
                let ctx = cc.egui_ctx.clone();
                app.screen_lock = Some(ScreenLockWatch::start(move || ctx.request_repaint()));
            }
        }
        app.regenerate();
        app
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::sync(&ctx);
        if self.screen != Screen::EmergencyKit && (self.screen != Screen::Main || self.nav != Nav::Settings) {
            self.settings_tab = state::SettingsTab::default();
            self.clear_account_form();
        }
        match self.screen {
            Screen::Lock if self.newer_vault => self.newer_vault_screen(ui),
            Screen::Lock => self.lock_screen(ui),
            Screen::Create => self.create_screen(ui),
            Screen::EmergencyKit => self.kit_screen(ui),
            Screen::Main => self.main_screen(ui),
            Screen::Busy => self.busy_screen(ui),
        }
        self.scrim(&ctx, ui.layer_id());
        self.approval_window(&ctx);
        self.cli_approval_window(&ctx);
        self.browser_approval_window(&ctx);
        self.passkey_approval_window(&ctx);
        self.save_approval_window(&ctx);
        self.details_approval_window(&ctx);
        self.recovery_window(&ctx);
        self.restore_window(&ctx);
        self.merge_window(&ctx);
        self.first_attachment_window(&ctx);
        self.rollback_window(&ctx);
        self.update_window(&ctx);
        if let Some((msg, _)) = &self.toast {
            egui::Area::new(egui::Id::unique("toast"))
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -28.0])
                .show(&ctx, |ui| {
                    // a raised white pill, like every control: the check says it worked, in the colour of "fine"
                    let pal = theme::pal();
                    egui::Frame::new()
                        .fill(pal.raised)
                        .stroke(egui::Stroke::new(1.0, pal.glass_edge))
                        .corner_radius(CornerRadius::same(22))
                        .shadow(egui::Shadow {
                            offset: [0, 10],
                            blur: 30,
                            spread: 0,
                            color: pal.shadow.gamma_multiply(1.6),
                        })
                        .inner_margin(Margin::symmetric(18, 12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                icons::Icon::CircleCheck.show(ui, 18.0, pal.ok);
                                ui.label(RichText::new(msg).color(pal.text));
                            });
                        });
                });
        }
        if self.shot.is_some() {
            self.quick_picture(ui);
        }
        theme::fit_text_to_screen(&ctx);
        self.quick_window(&ctx);
        self.screenshot(&ctx);
    }

    /// Runs before every `ui`, and also while the window is hidden (minimised or covered), when eframe runs no
    /// interface pass at all. Everything that must go on without the window being seen lives here: the idle lock, the
    /// lock on wake, clearing the clipboard, and calling the person back when something asks for approval.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.housekeeping(ctx);
        widgets::prompt_unseen(&mut self.ssh_prompt_since, ctx);
        widgets::prompt_unseen(&mut self.cli_prompt_since, ctx);
        widgets::prompt_unseen(&mut self.browser.prompt_since, ctx);
        widgets::prompt_unseen(&mut self.browser.passkey_window.since, ctx);
        widgets::prompt_unseen(&mut self.browser.save_window.since, ctx);
    }

    fn on_exit(&mut self) {
        self.clear_clipboard_on_exit();
        self.backup_if_due(true);
        self.agent.stop();
        self.cli.stop();
        self.browser.hub.stop();
    }
}
