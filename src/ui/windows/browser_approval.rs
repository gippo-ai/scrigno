//! Approve or refuse filling a login in on a page of the browser.

use super::decision;
use crate::browser::protocol::Want;
use crate::peer::display_name as name_of;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::theme::ink;
use crate::ui::widgets::{prompt_armed, radio_row};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn browser_approval_window(&mut self, ctx: &egui::Context) {
        // one decision at a time: a signature or a command comes first, and then this one is read from the start
        if self.session.is_none() || self.ssh_asks() || self.broker.is_waiting() {
            self.browser.prompt_since = None;
            return;
        }
        let ui_state = &mut self.browser;
        let Some(p) = ui_state.broker.front() else { return };
        let (serial, peer, question, logins) = (p.serial, p.peer.clone(), p.question.clone(), p.logins.to_vec());
        let armed = prompt_armed(&mut ui_state.prompt_since, &format!("browser-{serial}"), ctx);
        let first = question.login.clone().or_else(|| logins.first().map(|l| l.id.clone()));
        let mut picked = match ui_state.picked.take() {
            Some((of, id)) if of == serial => id,
            _ => first.unwrap_or_default(),
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique(("browser-approve", serial))).show(ctx, |ui| {
            ui.set_width(480.0);
            decision::padded(ui, |ui| {
                let who = name_of(&peer.requester_path);
                let title = t!("Fill in a login?", "Compilare un login?");
                let sentence = tf!("“{}” asks for this page", "«{}» lo chiede per questa pagina", who);
                decision::head(ui, Icon::Globe, false, title, &sentence);
                decision::facts(ui, |f| {
                    f.row(t!("Page", "Pagina"), |ui| {
                        // the one thing to check: large, and in a face where look-alike letters differ
                        let address = RichText::new(question.page.to_string()).monospace().size(14.0);
                        ui.add(egui::Label::new(address.color(ink())).wrap());
                        if !question.page.is_https() {
                            decision::caution(ui, t!("The connection is not encrypted", "La connessione non è cifrata"));
                        }
                    });
                    f.row(t!("Login", "Login"), |ui| {
                        // as tall as its rows, up to five: a scroll area alone would start out shorter than two
                        let height = 32.0 * logins.len().min(5) as f32;
                        egui::ScrollArea::vertical()
                            .id_salt("browser-logins")
                            .max_height(height)
                            .min_scrolled_height(height)
                            .show(ui, |ui| {
                                for login in &logins {
                                    if radio_row(ui, picked == login.id, &login.title, &login.username).clicked() {
                                        picked = login.id.clone();
                                    }
                                }
                            });
                    });
                    f.row(t!("Fills in", "Compila"), |ui| {
                        let fields: Vec<_> = question.want.iter().map(|w: &Want| w.label()).collect();
                        ui.label(decision::value(fields.join(", ")));
                    });
                    f.row(t!("Browser", "Browser"), |ui| {
                        ui.label(decision::value(who.clone()));
                        if !peer.requester_path.is_empty() {
                            let path = crate::textsafe::printable(&peer.requester_path);
                            ui.add(egui::Label::new(decision::detail(path)).wrap());
                        }
                    });
                });
                ui.add_space(12.0);
                let note = if peer.requester_exe.is_some() {
                    t!(
                        "If you allow it, this browser fills in on this address without asking until Scrigno locks. \
                         Allow only if you have just asked for it in the browser.",
                        "Se consenti, questo browser compila su questo indirizzo senza chiedere fino al blocco di Scrigno. \
                         Consenti solo se lo hai appena chiesto tu nel browser."
                    )
                } else {
                    t!(
                        "The browser could not be identified: the approval is for this time only.",
                        "Non è stato possibile identificare il browser: l'autorizzazione vale solo per questa volta."
                    )
                };
                decision::note(ui, note);
                answer = decision::answers(ui, armed, t!("Allow", "Consenti"), t!("Deny", "Rifiuta"));
            });
        });
        match answer {
            Some(true) => self.browser_decide(Some(&picked)),
            Some(false) => self.browser_decide(None),
            None => self.browser.picked = Some((serial, picked)),
        }
    }
}
