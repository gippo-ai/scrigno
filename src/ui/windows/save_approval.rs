//! Save a login from the browser, as a new one or as the new password of one that is there: typed in the page, or with a
//! password made here.

use super::decision;
use crate::browser::saving::{Choice, Keep};
use crate::generator::{GenType, GeneratorSettings, generate_within};
use crate::peer::display_name as name_of;
use crate::textsafe::printable;
use crate::ui::App;
use crate::ui::browser::BrowserUi;
use crate::ui::icons::Icon;
use crate::ui::theme::ink;
use crate::ui::widgets::{PromptClock, check_box, prompt_armed, radio_row, text_button};
use eframe::egui::{self, Align, Layout, RichText};
use zeroize::Zeroizing;

/// The window's own state, for the request on screen.
#[derive(Default)]
pub(in crate::ui) struct SaveWindow {
    pub since: PromptClock,
    /// Which request the rest is about.
    serial: u64,
    /// Where it goes, once it is known: the identifier of a login, or nothing for a new one.
    picked: Option<String>,
    /// The password to give as the one in use (`Choice::Save::past`), once it is known, and the login that is about.
    past: Option<Option<usize>>,
    past_of: Option<String>,
    /// The person went on without saying where, or which password is in use.
    missing: bool,
    /// The username of a new login: the page may not have shown it, or not where Scrigno looks.
    username: String,
    /// The password is shown.
    shown: bool,
    /// The password made here, when the page wants one, and how.
    made: Zeroizing<String>,
    recipe: GeneratorSettings,
}

impl SaveWindow {
    fn make(&mut self, room: usize) {
        self.made = Zeroizing::new(generate_within(&mut self.recipe, room).0);
    }
}

impl App {
    pub(in crate::ui) fn save_approval_window(&mut self, ctx: &egui::Context) {
        // one decision at a time, in the order of the windows
        let browser = self.browser.broker.is_waiting() || self.browser.passkeys.is_waiting();
        let Some(session) = self
            .session
            .as_ref()
            .filter(|_| !self.ssh_asks() && !self.broker.is_waiting() && !browser)
        else {
            self.browser.save_window.since = None;
            return;
        };
        let BrowserUi {
            saving,
            save_window: state,
            ..
        } = &mut self.browser;
        let Some(p) = saving.front() else { return };
        let armed = prompt_armed(&mut state.since, &format!("save-{}", p.serial), ctx);
        if state.serial != p.serial {
            state.serial = p.serial;
            state.picked = p.proposed.map(String::from);
            state.missing = false;
            state.past_of = None;
            state.past = None;
            state.username = p.keep.username().into();
            state.shown = false;
            if let Keep::Wanted(w) = p.keep {
                // the person's own settings, of which a change made here is for this site alone
                state.recipe = session.data.settings.generator.clone();
                state.make(w.room());
            }
        }
        let mut answer = None;
        let mut unsaid = false;
        egui::Modal::new(egui::Id::unique(("save-approve", p.serial))).show(ctx, |ui| {
            ui.set_width(480.0);
            decision::padded(ui, |ui| {
                let who = name_of(&p.peer.requester_path);
                let (title, sentence) = match p.keep {
                    Keep::Wanted(w) if w.change => (
                        t!("Change the password?", "Cambiare la password?"),
                        tf!("A page asks for it in “{}”", "Lo chiede una pagina in «{}»", who),
                    ),
                    Keep::Typed(_) => (
                        t!("Save this login?", "Salvare questo login?"),
                        tf!("It was typed in “{}”", "È stato scritto in «{}»", who),
                    ),
                    Keep::Wanted(_) => (
                        t!("Create a password?", "Creare una password?"),
                        tf!("A page wants it in “{}”", "La chiede una pagina in «{}»", who),
                    ),
                };
                decision::head(ui, Icon::Globe, false, title, &sentence);
                decision::facts(ui, |f| {
                    f.row(t!("Page", "Pagina"), |ui| {
                        let address = RichText::new(p.page.to_string()).monospace().size(14.0);
                        ui.add(egui::Label::new(address.color(ink())).wrap());
                        if !p.page.is_https() {
                            decision::caution(ui, t!("The connection is not encrypted", "La connessione non è cifrata"));
                        }
                    });
                    let place = if p.keep.is_change() {
                        t!("Login", "Login")
                    } else {
                        t!("Save in", "Salva in")
                    };
                    f.row(place, |ui| {
                        // as tall as its rows, up to five
                        let height = 32.0 * p.targets.len().min(5) as f32;
                        egui::ScrollArea::vertical()
                            .id_salt("save-targets")
                            .max_height(height)
                            .min_scrolled_height(height)
                            .show(ui, |ui| {
                                for t in p.targets {
                                    let on = state.picked.as_ref() == Some(&t.id);
                                    if radio_row(ui, on, &t.title, &t.username).clicked() {
                                        state.picked = Some(t.id.clone());
                                        state.missing = false;
                                    }
                                }
                            });
                        if state.missing && state.picked.is_none() {
                            decision::caution(ui, t!("Choose which login", "Scegli quale login"));
                        }
                    });
                    let target = p.targets.iter().find(|t| state.picked.as_ref() == Some(&t.id));
                    // the name of a login that is there is beside its title
                    if target.is_some_and(|t| t.username.is_empty()) {
                        f.row(t!("Username", "Nome utente"), |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.username)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(t!("None on the page", "Assente nella pagina")),
                            );
                        });
                    }
                    let given = matches!(p.keep, Keep::Wanted(w) if w.current);
                    if let Some(t) = target.filter(|t| given && !t.id.is_empty()) {
                        if state.past_of != state.picked {
                            state.past_of = state.picked.clone();
                            // after a recent change only the person knows whether the site took it
                            state.past = t.before_tries(crate::time::now()).is_none().then_some(None);
                        }
                        unsaid = state.past.is_none();
                        f.row(t!("Current one", "Attuale"), |ui| {
                            let tried = t.before_tries(crate::time::now());
                            current_password(ui, &t.past, tried, &mut state.past);
                            if state.missing && state.past.is_none() {
                                decision::caution(ui, t!("Choose which one the site has", "Scegli quale ha il sito"));
                            }
                        });
                    }
                    if matches!(p.keep, Keep::Wanted(w) if w.change && !w.current) {
                        f.row(t!("Current one", "Attuale"), |ui| {
                            ui.add(egui::Label::new(decision::detail(t!(
                                "Something is typed for it in the page, and stays as it is. If it is wrong, cancel and empty the field",
                                "Nella pagina c'è già scritto qualcosa, che resta com'è. Se è sbagliato, annulla e svuota il campo"
                            ))).wrap());
                        });
                    }
                    let label = if p.keep.is_change() {
                        t!("New one", "Nuova")
                    } else {
                        "Password"
                    };
                    f.row(label, |ui| match p.keep {
                        Keep::Typed(typed) => typed_password(ui, &typed.password, &mut state.shown),
                        Keep::Wanted(wanted) => made_password(ui, state, wanted.room()),
                    });
                    f.row("Browser", |ui| {
                        ui.label(decision::value(who.clone()));
                        if !p.peer.requester_path.is_empty() {
                            ui.add(egui::Label::new(decision::detail(printable(&p.peer.requester_path))).wrap());
                        }
                    });
                });
                ui.add_space(12.0);
                let target = p.targets.iter().find(|t| state.picked.as_ref() == Some(&t.id));
                let new = target.is_some_and(|t| t.id.is_empty());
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
                let save = match (p.keep, new) {
                    (Keep::Wanted(_), true) => t!("Save and fill in", "Salva e compila"),
                    (Keep::Wanted(_), false) => t!("Update and fill in", "Aggiorna e compila"),
                    (_, true) => t!("Save", "Salva"),
                    (_, false) => t!("Update", "Aggiorna"),
                };
                let no = match p.keep {
                    Keep::Typed(_) => t!("Don't save", "Non salvare"),
                    Keep::Wanted(_) => t!("Cancel", "Annulla"),
                };
                answer = decision::answers(ui, armed, save, no);
            });
        });
        let choice = match (answer, state.picked.clone()) {
            (None, _) => return,
            (Some(false), _) => Choice::Deny,
            (Some(true), picked) if unsaid || picked.is_none() => {
                state.missing = true;
                return;
            }
            (Some(true), picked) => Choice::Save {
                id: picked.unwrap_or_default(),
                username: state.username.clone(),
                made: std::mem::take(&mut state.made),
                past: state.past.flatten(),
            },
        };
        self.save_decide(choice);
    }
}

/// A row of its own height: `text`, and a button at the far end. Returns whether it was pressed.
fn password_row(ui: &mut egui::Ui, text: &str, button: &str) -> bool {
    let mut pressed = false;
    let row = egui::vec2(ui.available_width(), 18.0);
    ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Min), |ui| {
        pressed = text_button(ui, button).clicked();
        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
            let text = RichText::new(text).monospace().size(13.5).color(ink());
            ui.add(egui::Label::new(text).wrap());
        });
    });
    pressed
}

/// The password the page asks for beside the new one: the login's, or one it had before, for a change that the site did not
/// take. `tried` is the one from before the changes of the last few minutes: then nothing is picked until the person does.
fn current_password(ui: &mut egui::Ui, past: &[i64], tried: Option<usize>, picked: &mut Option<Option<usize>>) {
    if past.is_empty() {
        ui.label(RichText::new("•".repeat(10)).monospace().size(13.5).color(ink()));
    } else {
        if tried.is_some() {
            ui.label(decision::value(t!(
                "Did the site take the last change?",
                "Il sito ha accettato l'ultimo cambio?"
            )));
        }
        let (now, how) = match tried {
            None => (t!("The one in the login", "Quella del login"), ""),
            Some(_) => (t!("Yes", "Sì"), t!("the one in the login", "quella del login")),
        };
        if radio_row(ui, *picked == Some(None), now, how).clicked() {
            *picked = Some(None);
        }
        for (n, at) in past.iter().enumerate() {
            let when = tf!("until {}", "fino al {}", crate::time::fmt_time(*at));
            let (name, when) = if tried == Some(n) {
                (t!("No", "No"), tf!("the one {when}", "quella {when}"))
            } else {
                (t!("The one before", "Precedente"), when)
            };
            if radio_row(ui, *picked == Some(Some(n)), name, &when).clicked() {
                *picked = Some(Some(n));
            }
        }
    }
    ui.label(decision::detail(t!(
        "Filled in too: it must be the one the site has now",
        "Viene compilata: dev'essere quella che il sito ha ora"
    )));
}

fn typed_password(ui: &mut egui::Ui, password: &str, shown: &mut bool) {
    let pressed = if *shown {
        password_row(ui, &printable(password), t!("Hide", "Nascondi"))
    } else {
        // always as many: the length is nobody's business
        password_row(ui, &"•".repeat(10), t!("Show", "Mostra"))
    };
    *shown ^= pressed;
}

/// The password made here, with what sites have rules about: how long it is, and whether it has symbols.
fn made_password(ui: &mut egui::Ui, state: &mut SaveWindow, room: usize) {
    let mut again = password_row(ui, &state.made, t!("Another", "Un'altra"));
    let recipe = &mut state.recipe;
    let (lo, hi) = recipe.kind.range();
    let unit = recipe.kind.unit();
    let random = recipe.kind == GenType::Random;
    let hi = if random { hi.min(room) } else { hi };
    ui.spacing_mut().slider_width = 150.0;
    ui.spacing_mut().item_spacing.x = 8.0;
    let slider = egui::Slider::new(recipe.size_mut(), lo.min(hi)..=hi).text(unit);
    again |= ui.add(slider).changed();
    if random {
        again |= check_box(ui, &mut recipe.include_symbols, t!("Symbols", "Simboli")).changed();
    }
    if again {
        state.make(room);
    }
}
