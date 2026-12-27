//! Approve or refuse making a passkey for a site, or signing in with one.

use super::decision::{self, Answered};
use crate::browser::ceremony::{Kind, Verify};
use crate::browser::passkeys::Choice;
use crate::peer::display_name as name_of;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::secret::{SecretText, SecretUi};
use crate::ui::theme::{danger, ink};
use crate::ui::widgets::{PromptClock, prompt_armed, radio_row};
use eframe::egui::{self, RichText};

/// The window's own state, for the request on screen.
#[derive(Default)]
pub(in crate::ui) struct PasskeyWindow {
    pub since: PromptClock,
    /// Which request the rest is about.
    serial: u64,
    picked: String,
    password: SecretText,
    error: Option<&'static str>,
}

impl PasskeyWindow {
    /// Which request the typed password and the choice are for.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Forget what was typed and picked.
    pub fn clear(&mut self) {
        *self = PasskeyWindow::default();
    }
}

impl App {
    pub(in crate::ui) fn passkey_approval_window(&mut self, ctx: &egui::Context) {
        // one decision at a time, in the order of the windows
        let others = self.ssh_asks() || self.broker.is_waiting() || self.browser.broker.is_waiting();
        if self.session.is_none() || others {
            self.browser.passkey_window.since = None;
            return;
        }
        let first_ever = self.data().is_some_and(|d| !d.has_passkeys());
        let Some(p) = self.browser.passkeys.front() else { return };
        let (serial, peer, page) = (p.serial, p.peer.clone(), p.page.to_string());
        let (ceremony, accounts, exists) = (p.ceremony.clone(), p.accounts.to_vec(), p.exists);
        let state = &mut self.browser.passkey_window;
        let armed = prompt_armed(&mut state.since, &format!("passkey-{serial}"), ctx);
        if state.serial != serial {
            state.serial = serial;
            state.picked = accounts.first().map(|a| a.id.clone()).unwrap_or_default();
            state.password.clear();
            state.error = None;
        }
        let creating = matches!(ceremony.kind, Kind::Create { .. });
        // a site that is told "there is one already" gets no signature, so nobody has to be verified for it
        let ask_password = ceremony.verify != Verify::Discouraged && !exists;
        let required = ceremony.verify == Verify::Required;
        let mut answer = None;
        egui::Modal::new(egui::Id::unique(("passkey-approve", serial))).show(ctx, |ui| {
            ui.set_width(480.0);
            decision::padded(ui, |ui| {
                let who = name_of(&peer.requester_path);
                let (title, sentence) = if exists {
                    (
                        t!("There is a passkey already", "C'è già una passkey"),
                        t!(
                            "This account of the site has one in Scrigno, so it does not need another.",
                            "Questo account del sito ne ha una in Scrigno: non ne serve un'altra."
                        )
                        .to_string(),
                    )
                } else if creating {
                    (
                        t!("Create a passkey?", "Creare una passkey?"),
                        tf!("The site asks for it in “{}”", "Il sito la chiede in «{}»", who),
                    )
                } else {
                    (
                        t!("Sign in with a passkey?", "Accedere con una passkey?"),
                        tf!("The site asks for it in “{}”", "Il sito la chiede in «{}»", who),
                    )
                };
                decision::head(ui, Icon::Key, false, title, &sentence);
                decision::facts(ui, |f| {
                    f.row(t!("Site", "Sito"), |ui| {
                        let site = RichText::new(&ceremony.rp_id).monospace().size(14.0).color(ink());
                        ui.add(egui::Label::new(site).wrap());
                        if page != format!("https://{}", ceremony.rp_id) {
                            ui.add(egui::Label::new(decision::code(&page)).wrap());
                        }
                    });
                    if !exists {
                        let label = if creating {
                            t!("Keep it in", "Salva in")
                        } else {
                            t!("Account", "Account")
                        };
                        f.row(label, |ui| {
                            // as tall as its rows, up to five
                            let height = 32.0 * accounts.len().min(5) as f32;
                            egui::ScrollArea::vertical()
                                .id_salt("passkey-accounts")
                                .max_height(height)
                                .min_scrolled_height(height)
                                .show(ui, |ui| {
                                    for a in &accounts {
                                        if radio_row(ui, state.picked == a.id, &a.title, &a.name).clicked() {
                                            state.picked = a.id.clone();
                                        }
                                    }
                                });
                        });
                    }
                    if ask_password {
                        let (hint, why) = if required {
                            (
                                t!("Master password", "Password principale"),
                                t!(
                                    "The site wants to know that it is you.",
                                    "Il sito vuole sapere che sei tu."
                                ),
                            )
                        } else {
                            (
                                t!("Master password (optional)", "Password principale (facoltativa)"),
                                t!(
                                    "It proves that it is you: some sites refuse a passkey without it.",
                                    "Dimostra che sei tu: alcuni siti rifiutano una passkey senza."
                                ),
                            )
                        };
                        f.row(t!("Password", "Password"), |ui| {
                            let field = ui.secret_edit(
                                egui::TextEdit::singleline(&mut state.password)
                                    .password(true)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(hint),
                            );
                            if field.changed() {
                                state.error = None;
                            }
                            if armed && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                answer = Some(Answered::Allow);
                            }
                            match state.error {
                                Some(e) => ui.label(RichText::new(e).size(12.0).color(danger())),
                                None => ui.label(decision::detail(why)),
                            };
                        });
                    }
                    f.row("Browser", |ui| {
                        ui.label(decision::value(who.clone()));
                        if !peer.requester_path.is_empty() {
                            let path = crate::textsafe::printable(&peer.requester_path);
                            ui.add(egui::Label::new(decision::detail(path)).wrap());
                        }
                    });
                });
                ui.add_space(12.0);
                if creating && !exists && first_ever {
                    decision::note(
                        ui,
                        t!(
                            "This is the first passkey in this vault. From now on versions of Scrigno without passkeys \
                             cannot open it: update every computer that shares it.",
                            "È la prima passkey di questo archivio. Da ora le versioni di Scrigno senza passkey non \
                             potranno aprirlo: aggiorna tutti i computer che lo condividono."
                        ),
                    );
                    ui.add_space(6.0);
                }
                decision::note(
                    ui,
                    t!(
                        "Allow only if you have just asked for it on this site. It is asked every time.",
                        "Consenti solo se lo hai appena chiesto tu su questo sito. Viene chiesto ogni volta."
                    ),
                );
                let allow = if exists {
                    t!("Tell the site", "Dillo al sito")
                } else if creating {
                    t!("Create", "Crea")
                } else {
                    t!("Sign in", "Accedi")
                };
                let other = t!("Use the browser", "Usa il browser");
                let pressed = decision::three_answers(ui, armed, allow, t!("Deny", "Rifiuta"), Some(other));
                answer = pressed.or(answer.take());
            });
        });
        let verified = match answer {
            Some(Answered::Allow) if required && ask_password || !self.browser.passkey_window.password.is_empty() => {
                let right = self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.verify_password(&self.browser.passkey_window.password));
                if !right {
                    let state = &mut self.browser.passkey_window;
                    state.error = Some(if state.password.is_empty() {
                        t!("Type the master password", "Digita la password principale")
                    } else {
                        t!("Wrong master password", "Password principale errata")
                    });
                    state.password.clear();
                    return;
                }
                true
            }
            _ => false,
        };
        let id = self.browser.passkey_window.picked.clone();
        match answer {
            Some(Answered::Allow) => self.passkey_decide(Choice::Allow { id, verified }),
            Some(Answered::Deny) => self.passkey_decide(Choice::Deny),
            Some(Answered::Other) => self.passkey_decide(Choice::Browser),
            None => {}
        }
    }
}
