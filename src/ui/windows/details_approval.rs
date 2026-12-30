//! Fill in a card or a person's details on a page of the browser. Asked every time: a card belongs to no address, so only the
//! person can tell whether the page is the right one.

use super::decision;
use crate::browser::details::{Choice, Offer, Part, proposed};
use crate::peer::display_name as name_of;
use crate::ui::App;
use crate::ui::browser::BrowserUi;
use crate::ui::icons::Icon;
use crate::ui::theme::ink;
use crate::ui::widgets::{PromptClock, prompt_armed, radio_row};
use eframe::egui::{self, RichText};

/// The window's own state, for the request on screen.
#[derive(Default)]
pub(in crate::ui) struct DetailsWindow {
    since: PromptClock,
    /// Which request the rest is about.
    serial: u64,
    card: Option<String>,
    person: Option<String>,
}

impl App {
    pub(in crate::ui) fn details_approval_window(&mut self, ctx: &egui::Context) {
        // one decision at a time, in the order of the windows
        let others = self.ssh_asks() || self.broker.is_waiting() || self.browser.asks_before_details();
        if self.session.is_none() || others {
            self.browser.details_window.since = None;
            return;
        }
        let BrowserUi {
            details,
            details_window: state,
            ..
        } = &mut self.browser;
        let Some(p) = details.front() else { return };
        let armed = prompt_armed(&mut state.since, &format!("details-{}", p.serial), ctx);
        if state.serial != p.serial {
            state.serial = p.serial;
            state.card = proposed(p.cards).map(|o| o.id.clone());
            state.person = proposed(p.people).map(|o| o.id.clone());
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::unique(("details-approve", p.serial))).show(ctx, |ui| {
            ui.set_width(480.0);
            decision::padded(ui, |ui| {
                let who = name_of(&p.peer.requester_path);
                let title = t!("Fill in your details?", "Compilare i tuoi dati?");
                let sentence = tf!("“{}” asks for this page", "«{}» lo chiede per questa pagina", who);
                decision::head(ui, Icon::Globe, false, title, &sentence);
                decision::facts(ui, |f| {
                    f.row(t!("Page", "Pagina"), |ui| {
                        // the one thing to check: large, and in a face where look-alike letters differ
                        let address = RichText::new(p.page.to_string()).monospace().size(14.0);
                        ui.add(egui::Label::new(address.color(ink())).wrap());
                        if !p.page.is_https() {
                            decision::caution(ui, t!("The connection is not encrypted", "La connessione non è cifrata"));
                        }
                        if p.has_login {
                            ui.label(decision::detail(t!(
                                "You have a login saved for this address",
                                "Hai un login salvato per questo indirizzo"
                            )));
                        }
                    });
                    // before the choices it follows: in a low window it must not be the part that is scrolled away
                    f.row(t!("Fills in", "Compila"), |ui| {
                        let picked = [chosen(p.cards, &state.card), chosen(p.people, &state.person)];
                        let kinds: Vec<_> = (picked.into_iter().flatten())
                            .flat_map(|o| o.gives.iter().map(|k| k.label()))
                            .collect();
                        let text = if kinds.is_empty() {
                            t!("nothing", "niente").into()
                        } else {
                            kinds.join(", ")
                        };
                        ui.add(egui::Label::new(decision::value(text)).wrap());
                    });
                    let card = t!("Card", "Carta");
                    if !p.cards.is_empty() {
                        f.row(card, |ui| pick(ui, "details-cards", p.cards, &mut state.card));
                    } else if p.is_card_refused() {
                        f.row(card, |ui| {
                            say(
                                ui,
                                t!(
                                    "Not given over a connection that is not encrypted",
                                    "Non viene data su una connessione non cifrata"
                                ),
                            );
                        });
                    } else if p.details.framed {
                        f.row(card, |ui| {
                            say(
                                ui,
                                t!(
                                    "The page keeps its fields in a frame of another site, where Scrigno has no access: copy the \
                                     card from Scrigno",
                                    "La pagina tiene i suoi campi in un riquadro di un altro sito, dove Scrigno non ha accesso: \
                                     copia la carta da Scrigno"
                                ),
                            );
                        });
                    }
                    if !p.people.is_empty() {
                        f.row(t!("Identity", "Identità"), |ui| {
                            match p.details.part {
                                Some(Part::Shipping) => say(ui, t!("For the delivery address", "Per l'indirizzo di spedizione")),
                                Some(Part::Billing) => say(ui, t!("For the billing address", "Per l'indirizzo di fatturazione")),
                                None => {}
                            }
                            pick(ui, "details-people", p.people, &mut state.person);
                            if chosen(p.people, &state.person).is_some_and(|o| o.in_one_piece) {
                                say(
                                    ui,
                                    t!(
                                        "Its address is in one line, and the page wants it in parts: edit the identity to split it",
                                        "Il suo indirizzo è in una riga sola e la pagina lo vuole diviso: modifica l'identità per dividerlo"
                                    ),
                                );
                            }
                        });
                    }
                    f.row("Browser", |ui| {
                        ui.label(decision::value(who.clone()));
                        if !p.peer.requester_path.is_empty() {
                            let path = crate::textsafe::printable(&p.peer.requester_path);
                            ui.add(egui::Label::new(decision::detail(path)).wrap());
                        }
                    });
                });
                ui.add_space(12.0);
                decision::note(
                    ui,
                    t!(
                        "Scrigno cannot tell whether this site is the real one: check its address. It asks you every time.",
                        "Scrigno non può sapere se questo sito è quello vero: controlla l'indirizzo. Te lo chiede ogni volta."
                    ),
                );
                let ready = state.card.is_some() || state.person.is_some();
                answer = decision::answers_when(ui, armed, ready, t!("Fill in", "Compila"), t!("Deny", "Rifiuta"));
            });
        });
        let choice = match answer {
            None => return,
            Some(false) => Choice::Deny,
            Some(true) => Choice::Give {
                card: state.card.take(),
                person: state.person.take(),
            },
        };
        self.details_decide(choice);
    }
}

fn chosen<'a>(offers: &'a [Offer], picked: &Option<String>) -> Option<&'a Offer> {
    offers.iter().find(|o| picked.as_ref() == Some(&o.id))
}

fn say(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(decision::detail(text)).wrap());
}

/// The offers, and none of them.
fn pick(ui: &mut egui::Ui, id: &str, offers: &[Offer], picked: &mut Option<String>) {
    // as tall as its rows, up to four
    let height = 32.0 * (offers.len() + 1).min(4) as f32;
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(height)
        .min_scrolled_height(height)
        .show(ui, |ui| {
            for o in offers {
                let detail = if o.expired {
                    tf!("{}, expired", "{}, scaduta", o.detail)
                } else {
                    o.detail.clone()
                };
                if radio_row(ui, picked.as_ref() == Some(&o.id), &o.title, &detail).clicked() {
                    *picked = Some(o.id.clone());
                }
            }
            if radio_row(ui, picked.is_none(), t!("None", "Nessuna"), "").clicked() {
                *picked = None;
            }
        });
}
