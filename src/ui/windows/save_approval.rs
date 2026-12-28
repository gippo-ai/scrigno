//! Save a login typed in the browser: as a new one, or as the new password of one that is there.

use super::decision;
use crate::browser::saving::Choice;
use crate::peer::display_name as name_of;
use crate::textsafe::printable;
use crate::ui::App;
use crate::ui::browser::BrowserUi;
use crate::ui::icons::Icon;
use crate::ui::theme::ink;
use crate::ui::widgets::{PromptClock, prompt_armed, radio_row, text_button};
use eframe::egui::{self, Align, Layout, RichText};

/// The window's own state, for the request on screen.
#[derive(Default)]
pub(in crate::ui) struct SaveWindow {
    pub since: PromptClock,
    /// Which request the rest is about.
    serial: u64,
    picked: String,
    /// The username of a new login: the page may not have shown it, or not where Scrigno looks.
    username: String,
    /// The password is shown.
    shown: bool,
}

impl App {
    pub(in crate::ui) fn save_approval_window(&mut self, ctx: &egui::Context) {
        // one decision at a time, in the order of the windows
        let browser = self.browser.broker.is_waiting() || self.browser.passkeys.is_waiting();
        if self.session.is_none() || self.ssh_asks() || self.broker.is_waiting() || browser {
            self.browser.save_window.since = None;
            return;
        }
        let BrowserUi {
            saving,
            save_window: state,
            ..
        } = &mut self.browser;
        let Some(p) = saving.front() else { return };
        let armed = prompt_armed(&mut state.since, &format!("save-{}", p.serial), ctx);
        if state.serial != p.serial {
            state.serial = p.serial;
            state.picked = p.targets.first().map(|t| t.id.clone()).unwrap_or_default();
            state.username = p.typed.username.clone();
            state.shown = false;
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::unique(("save-approve", p.serial))).show(ctx, |ui| {
            ui.set_width(480.0);
            decision::padded(ui, |ui| {
                let who = name_of(&p.peer.requester_path);
                let title = t!("Save this login?", "Salvare questo login?");
                let sentence = tf!("It was typed in “{}”", "È stato scritto in «{}»", who);
                decision::head(ui, Icon::Globe, false, title, &sentence);
                decision::facts(ui, |f| {
                    f.row(t!("Page", "Pagina"), |ui| {
                        let address = RichText::new(p.page.to_string()).monospace().size(14.0);
                        ui.add(egui::Label::new(address.color(ink())).wrap());
                        if !p.page.is_https() {
                            decision::caution(ui, t!("The connection is not encrypted", "La connessione non è cifrata"));
                        }
                    });
                    f.row(t!("Save in", "Salva in"), |ui| {
                        // as tall as its rows, up to five
                        let height = 32.0 * p.targets.len().min(5) as f32;
                        egui::ScrollArea::vertical()
                            .id_salt("save-targets")
                            .max_height(height)
                            .min_scrolled_height(height)
                            .show(ui, |ui| {
                                for t in p.targets {
                                    if radio_row(ui, state.picked == t.id, &t.title, &t.username).clicked() {
                                        state.picked = t.id.clone();
                                    }
                                }
                            });
                    });
                    let known = p.targets.iter().find(|t| t.id == state.picked && !t.username.is_empty());
                    f.row(t!("Username", "Nome utente"), |ui| match known {
                        Some(t) => {
                            ui.label(decision::value(t.username.clone()));
                        }
                        None => {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.username)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(t!("None on the page", "Assente nella pagina")),
                            );
                        }
                    });
                    f.row("Password", |ui| {
                        let text = if state.shown {
                            printable(&p.typed.password)
                        } else {
                            // always as many: the length is nobody's business
                            "•".repeat(10)
                        };
                        let toggle = if state.shown {
                            t!("Hide", "Nascondi")
                        } else {
                            t!("Show", "Mostra")
                        };
                        // a row of its own height, with the button at the far end
                        let row = egui::vec2(ui.available_width(), 18.0);
                        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Min), |ui| {
                            if text_button(ui, toggle).clicked() {
                                state.shown = !state.shown;
                            }
                            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                                let text = RichText::new(text).monospace().size(13.5).color(ink());
                                ui.add(egui::Label::new(text).wrap());
                            });
                        });
                    });
                    f.row("Browser", |ui| {
                        ui.label(decision::value(who.clone()));
                        if !p.peer.requester_path.is_empty() {
                            ui.add(egui::Label::new(decision::detail(printable(&p.peer.requester_path))).wrap());
                        }
                    });
                });
                ui.add_space(12.0);
                let target = p.targets.iter().find(|t| t.id == state.picked);
                let new = state.picked.is_empty();
                decision::note(
                    ui,
                    if new {
                        t!(
                            "It will be filled in on this address only. Save it only if you have just asked for it.",
                            "Verrà compilato solo su questo indirizzo. Salvalo solo se lo hai appena chiesto tu."
                        )
                    } else if target.is_some_and(|t| t.same) {
                        t!(
                            "This login has this password already.",
                            "Questo login ha già questa password."
                        )
                    } else {
                        t!(
                            "The password it has now goes to its history. Go on only if you have just asked for it.",
                            "La password che ha ora passa nella sua cronologia. Continua solo se lo hai appena chiesto tu."
                        )
                    },
                );
                let save = if new { t!("Save", "Salva") } else { t!("Update", "Aggiorna") };
                answer = decision::answers(ui, armed, save, t!("Don't save", "Non salvare"));
            });
        });
        let choice = match answer {
            None => return,
            Some(false) => Choice::Deny,
            Some(true) => Choice::Save {
                id: state.picked.clone(),
                username: state.username.clone(),
            },
        };
        self.save_decide(choice);
    }
}
