//! The quick search: a small window over any program, called by a shortcut the whole system knows (`crate::hotkey`). It copies
//! to the clipboard and goes away, and never types anything anywhere (ADR 0008).
//!
//! - `find`: what is found and what can be copied from it
//! - `view`: the window's content and its keys
//!
//! The program that was in front has to be there again **before** this window closes: when the window with the keyboard
//! closes, macOS brings the next one of the same program forward, which would be Scrigno's large one.

mod find;
mod view;

use crate::hotkey::{Hotkey, Keys, SUPPORTED};
use crate::idle::Activity;
use crate::ui::App;
use crate::ui::state::{Nav, Screen};
use crate::ui::theme;
use crate::vault::{CAPTURE_PROTECTION, Item, data_dir};
use eframe::egui::{self, ViewportBuilder, ViewportCommand, ViewportId};
use find::What;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use view::Decision;
pub(super) use view::SIZE;
use zeroize::Zeroize;

/// How long the window says what was copied. The other program is in front already.
const SAY: Duration = Duration::from_millis(900);
/// The longest wait for the other program to be in front.
const HAND_OVER: Duration = Duration::from_millis(400);
/// A search asked for while the vault was locked opens after it is unlocked, if that is soon.
const UNLOCK: Duration = Duration::from_secs(120);
/// For this long the item last used comes first: a card is copied three times in a row.
const RECENT: Duration = Duration::from_secs(120);

/// The choice of this computer: whether there is a shortcut, and which.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) struct Choice {
    pub(super) on: bool,
    pub(super) keys: Keys,
}

impl Choice {
    /// Anything that is not clearly "on" is off.
    fn parse(text: &str) -> Choice {
        let mut choice = Choice::default();
        for line in text.lines() {
            match line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) {
                Some(("shortcut", v)) => choice.on = v == "on",
                Some(("keys", v)) => choice.keys = Keys::from_text(v).unwrap_or_default(),
                _ => {}
            }
        }
        choice
    }

    fn render(self) -> String {
        let on = if self.on { "on" } else { "off" };
        format!("shortcut={on}\nkeys={}\n", self.keys.text())
    }
}

/// The window, from when it opens to when it is gone.
pub(super) struct Search {
    query: String,
    /// The item something was just copied from.
    recent: Option<String>,
    chosen: usize,
    /// It has had the keyboard: losing it now means the person went elsewhere.
    was_in_front: bool,
    /// The system was told what this window is.
    set_up: bool,
    /// The system showed it, keyboard included, without making Scrigno the program in front.
    floats: bool,
    over: Option<Over>,
}

/// What the window says before it goes.
struct Said {
    copied: bool,
    text: String,
}

/// It is done: it waits for the other program, and may say something meanwhile.
struct Over {
    say: Option<Said>,
    since: Instant,
}

impl Search {
    pub(super) fn new(recent: Option<String>) -> Search {
        Search {
            query: String::new(),
            recent,
            chosen: 0,
            was_in_front: false,
            set_up: false,
            floats: false,
            over: None,
        }
    }

    fn finish(&mut self, say: Option<Said>) {
        self.query.zeroize();
        self.over = Some(Over {
            say,
            since: Instant::now(),
        });
    }

    /// Whether the window can close now, being in front or not.
    fn gone(&self, in_front: bool) -> bool {
        self.over.as_ref().is_some_and(|over| {
            let passed = over.since.elapsed();
            match over.say {
                Some(_) => passed >= SAY,
                None => !in_front || passed >= HAND_OVER,
            }
        })
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.query.zeroize();
    }
}

pub(super) struct Quick {
    pub(super) choice: Choice,
    /// Why the shortcut does not work.
    pub(super) problem: Option<String>,
    /// The next combination pressed in the settings is the new shortcut.
    pub(super) picking: bool,
    hotkey: Option<Hotkey>,
    pressed: Arc<AtomicBool>,
    open: Option<Search>,
    after_unlock: Option<Activity>,
    /// The item last copied from, and when.
    used: Option<(String, Activity)>,
}

impl Quick {
    pub(super) fn load() -> Quick {
        let text = std::fs::read_to_string(data_dir().join("quick-search")).unwrap_or_default();
        Quick {
            choice: Choice::parse(&text),
            problem: None,
            picking: false,
            hotkey: None,
            pressed: Arc::default(),
            open: None,
            after_unlock: None,
            used: None,
        }
    }

    /// Remembers the choice. A failure only means it is not kept for the next start.
    pub(super) fn save(&self) {
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("quick-search"), self.choice.render());
    }

    /// Hold the shortcut, or let it go, as the choice says. While another one is being picked none is held: the system
    /// would keep the one there is from the window.
    pub(super) fn apply(&mut self, ctx: &egui::Context) {
        self.hotkey = None;
        self.problem = None;
        if !SUPPORTED || !self.choice.on || self.picking {
            return;
        }
        let (pressed, ctx) = (self.pressed.clone(), ctx.clone());
        let held = Hotkey::register(self.choice.keys, move || {
            pressed.store(true, Ordering::SeqCst);
            ctx.request_repaint_of(ViewportId::ROOT);
        });
        match held {
            Ok(hotkey) => self.hotkey = Some(hotkey),
            Err(e) => self.problem = Some(e),
        }
    }

    fn recent(&self) -> Option<String> {
        let (id, when) = self.used.as_ref()?;
        (when.elapsed() <= RECENT).then(|| id.clone())
    }

    /// Whether the front of the screen is still needed.
    pub(super) fn holds_the_front(&self) -> bool {
        self.after_unlock.is_some() || self.open.as_ref().is_some_and(|s| s.over.is_none())
    }

    /// The vault is locked: nothing found in it stays.
    pub(super) fn lock(&mut self) {
        self.open = None;
        self.after_unlock = None;
        self.used = None;
    }
}

impl App {
    /// Called from `logic`, so that it works while the main window is covered or minimised.
    pub(super) fn serve_quick(&mut self, ctx: &egui::Context) {
        if self.quick.pressed.swap(false, Ordering::SeqCst) {
            self.quick_pressed(ctx);
        }
        if let Some(asked) = &self.quick.after_unlock {
            if self.session.is_some() && self.screen == Screen::Main {
                self.quick.after_unlock = None;
                if self.can_search_now() {
                    self.quick.open = Some(Search::new(self.quick.recent()));
                }
            } else if asked.elapsed() > UNLOCK {
                self.quick.after_unlock = None;
                self.foreground.stay();
            }
        }
        if self.quick.open.is_some() {
            // a hidden window has no `ui` pass, and it is there that the small one is drawn
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn quick_pressed(&mut self, ctx: &egui::Context) {
        let recent = self.quick.recent();
        if let Some(open) = &mut self.quick.open {
            if open.over.is_none() {
                open.finish(None);
                if !self.foreground.taken() {
                    self.quick.open = None;
                }
            } else {
                // the last one is still saying what it copied
                self.foreground.take();
                *open = Search::new(recent);
            }
            return;
        }
        if self.session.is_some() && self.can_search_now() {
            self.foreground.take();
            self.quick.open = Some(Search::new(self.quick.recent()));
            return;
        }
        // to unlock, to accept an older vault, to answer a request: that is in the main window
        if self.screen == Screen::Lock && !self.newer_vault {
            self.quick.after_unlock = Some(Activity::now());
            self.focus_unlock = true;
        }
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        self.come_forward(ctx);
        if self.quick.after_unlock.is_none() {
            self.foreground.stay();
        }
    }

    /// Whether nothing more important waits for the person.
    fn can_search_now(&self) -> bool {
        self.screen == Screen::Main
            && self.session.as_ref().is_some_and(|s| s.rollback.is_none())
            && !self.agent.with(|s| !s.pending.is_empty())
            && !self.broker.is_waiting()
            && !self.browser.is_waiting()
    }

    /// The window itself: a second one of the same program, drawn while it is open.
    pub(super) fn quick_window(&mut self, ctx: &egui::Context) {
        if self.shot.is_some() {
            return;
        }
        let Some(mut search) = self.quick.open.take() else {
            return;
        };
        let hide = CAPTURE_PROTECTION && super::lifecycle::hidden_from_capture(self.data().map(|d| &d.settings));
        let items = self.data().map_or(&[][..], |d| &d.items);
        let mut used = false;
        let mut in_front = false;
        let decision = ctx.show_viewport_immediate(
            ViewportId::from_hash_of("quick search"),
            window(ctx, search.set_up),
            |ui, _| {
                theme::sync(ui.ctx());
                in_front = ui.input(|i| i.focused);
                used = ui.input(|i| !i.events.is_empty());
                if !std::mem::replace(&mut search.set_up, true) {
                    ui.ctx().send_viewport_cmd(ViewportCommand::ContentProtected(hide));
                    search.floats = crate::foreground::show_over_everything(title());
                }
                if !in_front && !search.was_in_front && !search.floats && search.over.is_none() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
                }
                if ui.input(|i| i.viewport().close_requested()) {
                    return Some(Decision::Leave);
                }
                view::show(ui, &mut search, items)
            },
        );
        if used {
            self.activity.touch();
        }
        if in_front {
            search.was_in_front = true;
        } else if search.was_in_front && search.over.is_none() {
            // the person went elsewhere, or a request came: do not bring back the program from before
            if self.can_search_now() {
                self.foreground.stay();
            }
            return;
        }
        match decision {
            // called from Scrigno itself: nobody to wait for
            Some(Decision::Leave) if !self.foreground.taken() => return,
            Some(Decision::Leave) => search.finish(None),
            Some(Decision::Copy(id, what)) => {
                let said = self.quick_copy(ctx, &id, what);
                search.finish(Some(said));
            }
            Some(Decision::Open(id)) => return self.show_from_quick(ctx, id),
            None => {}
        }
        if !search.gone(in_front) {
            self.quick.open = Some(search);
        }
        // hand the front over, and close, without waiting for the next event
        ctx.request_repaint();
    }

    /// Copies, and what to say about it.
    fn quick_copy(&mut self, ctx: &egui::Context, id: &str, what: What) -> Said {
        let value = self
            .item(id)
            .and_then(|i| Some((find::name(i, what)?, find::value(i, what)?)));
        match value {
            Some((name, value)) => {
                let copied = self.copy(ctx, &value, name);
                if copied {
                    self.quick.used = Some((id.to_owned(), Activity::now()));
                }
                let text = self.toast.as_ref().map(|(said, _)| said.clone()).unwrap_or_default();
                Said { copied, text }
            }
            None => Said {
                copied: false,
                text: t!("There is nothing to copy", "Non c'è niente da copiare").into(),
            },
        }
    }

    /// Show an item in the main window, as choosing it in the list does.
    fn show_from_quick(&mut self, ctx: &egui::Context, id: String) {
        self.foreground.stay();
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
        if !self.modal_open() && self.leave_draft() {
            self.nav = Nav::All;
            self.search.zeroize();
            self.selected = Some(id);
        }
    }

    /// The search as a check picture shows it (`--view quick`): in the main window, which is the one photographed.
    pub(super) fn quick_picture(&mut self, ui: &mut egui::Ui) {
        let Some(mut search) = self.quick.open.take() else {
            return;
        };
        let items: &[Item] = self.data().map_or(&[], |d| &d.items);
        let place = egui::Rect::from_center_size(ui.max_rect().center(), SIZE);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        child.set_clip_rect(place);
        view::show(&mut child, &mut search, items);
        self.quick.open = Some(search);
    }

    pub(super) fn show_quick_picture(&mut self, query: &str) {
        let mut search = Search::new(None);
        search.query = query.into();
        self.quick.open = Some(search);
    }
}

/// The name of the window, for the system.
fn title() -> &'static str {
    t!("Scrigno – quick search", "Scrigno – ricerca rapida")
}

fn window(ctx: &egui::Context, set_up: bool) -> ViewportBuilder {
    let window = ViewportBuilder::default()
        .with_title(title())
        .with_inner_size(SIZE)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false);
    if cfg!(target_os = "macos") {
        // no bar and no buttons, but the corners and the shadow of the system's windows;
        // hidden until it is set up: once shown on the desktop it stays there, under a program in full screen
        return window
            .with_visible(set_up)
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_titlebar_buttons_shown(false);
    }
    let window = window.with_decorations(false);
    // where macOS puts it by itself: in the middle
    match ctx.input(|i| i.viewport().monitor_size) {
        Some(screen) => window.with_position(((screen - SIZE) / 2.0).to_pos2()),
        None => window,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_round_trips_and_junk_means_off() {
        let keys = Keys::from_text("control+shift+k").unwrap();
        for choice in [Choice { on: true, keys }, Choice { on: false, keys }] {
            assert_eq!(Choice::parse(&choice.render()), choice);
        }
        assert_eq!(Choice::parse(""), Choice::default());
        assert!(!Choice::default().on, "nobody loses a combination without asking");
        assert_eq!(Choice::parse("shortcut=yes\nkeys=k\nmore"), Choice::default());
    }

    #[test]
    fn the_window_waits_for_the_other_program_before_it_closes() {
        let mut search = Search::new(None);
        assert!(!search.gone(true) && !search.gone(false), "still in use");
        search.query = "bank".into();
        search.finish(None);
        assert!(search.query.is_empty());
        assert!(!search.gone(true), "the other program is not in front yet");
        assert!(search.gone(false));
        search.over.as_mut().unwrap().since -= HAND_OVER;
        assert!(search.gone(true), "it never came: close anyway");
        search.finish(Some(Said {
            copied: true,
            text: "Copied".into(),
        }));
        assert!(!search.gone(false), "there is something to read");
        search.over.as_mut().unwrap().since -= SAY;
        assert!(search.gone(false));
    }
}
