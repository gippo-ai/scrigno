//! The "browser" page of the settings: the switch, the browsers found, how to add the extension, and what was asked.

use super::settings_card;
use crate::browser::bundle;
use crate::browser::connect::{Found, State};
use crate::time::fmt_time;
use crate::ui::App;
use crate::ui::browser::BrowserUi;
use crate::ui::theme::{danger, good, ink, muted, semibold};
use crate::ui::widgets::{Tone, check_box, pill, tonal_button};
use crate::vault::{ActivityEntry, Settings, VaultData, data_dir};
use eframe::egui::{self, Align, Layout, RichText};

/// What the page shows, gathered before it is drawn.
pub(super) struct View {
    pub found: Vec<Found>,
    pub recent: Vec<ActivityEntry>,
    pub errors: Vec<String>,
    /// The folder the extension is in.
    pub folder: String,
}

impl View {
    pub fn of(state: &mut BrowserUi, data: &VaultData, shown: bool) -> View {
        View {
            // looked up only while the page is open
            found: if shown { state.found() } else { vec![] },
            recent: data.browser_activity.iter().rev().take(8).cloned().collect(),
            errors: state.hub.error().into_iter().chain(state.trouble.clone()).collect(),
            folder: bundle::dir(&data_dir()).display().to_string(),
        }
    }
}

/// What the person asked for.
#[derive(Default)]
pub(super) struct Choice {
    /// Connect or disconnect this browser.
    pub connect: Option<(&'static str, bool)>,
    pub copy_folder: bool,
}

impl App {
    pub(super) fn browser_choice(&mut self, ctx: &egui::Context, choice: &Choice, view: &View) {
        if let Some((name, on)) = choice.connect {
            self.browser.connect(name, on);
        }
        if choice.copy_folder {
            ctx.copy_text(view.folder.clone());
            self.toast(t!("Path copied", "Percorso copiato"));
        }
    }
}

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(muted())
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).family(semibold()).color(ink()));
}

pub(super) fn browser_card(ui: &mut egui::Ui, st: &mut Settings, view: &View) -> Choice {
    let mut choice = Choice::default();
    settings_card(ui, "Browser", |ui| {
        check_box(
            ui,
            &mut st.browser_enabled,
            t!(
                "Fill in and save logins in the browser, when I ask there",
                "Compila e salva i login nel browser, quando lo chiedo da lì"
            ),
        );
        ui.label(small(t!(
            "A login is filled in only on the address saved in it: a subdomain must be saved too. The first time on a site \
             Scrigno asks you to confirm, then remembers it until it locks. Nothing goes over the network.",
            "Un login viene compilato solo sull'indirizzo salvato al suo interno: anche un sottodominio va salvato. La prima \
             volta su un sito Scrigno chiede conferma, poi la ricorda fino al blocco. Nulla passa dalla rete."
        )));
        for e in &view.errors {
            ui.label(RichText::new(e).color(danger()));
        }
        if st.browser_enabled {
            heading(ui, t!("1. Connect the browser", "1. Collega il browser"));
            if view.found.is_empty() {
                ui.label(small(t!(
                    "No supported browser was found: Chrome or Chromium, and on macOS also Arc and Dia.",
                    "Nessun browser supportato trovato: Chrome o Chromium, e su macOS anche Arc e Dia."
                )));
            }
            for b in &view.found {
                browser_row(ui, b, &mut choice);
            }
            heading(
                ui,
                t!(
                    "2. Add the extension, once per browser",
                    "2. Aggiungi l'estensione, una volta per browser"
                ),
            );
            ui.label(small(t!(
                "Open chrome://extensions, turn on “Developer mode”, choose “Load unpacked” and pick this folder:",
                "Apri chrome://extensions, attiva «Modalità sviluppatore», scegli «Carica estensione non pacchettizzata» e \
                 seleziona questa cartella:"
            )));
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    choice.copy_folder = tonal_button(ui, None, t!("Copy path", "Copia percorso")).clicked();
                    let path = RichText::new(&view.folder).monospace().size(11.0).color(ink());
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(path).truncate());
                    });
                });
            });
            if cfg!(target_os = "macos") {
                ui.label(small(t!(
                    "In the window that picks a folder, press ⌘⇧G and paste the path.",
                    "Nella finestra che sceglie la cartella premi ⌘⇧G e incolla il percorso."
                )));
            }
            heading(ui, t!("3. Use it", "3. Usala"));
            // the ones of `extension/manifest.json`
            let keys = if cfg!(target_os = "macos") {
                "⌘⇧Y"
            } else {
                t!("Alt+Shift+F", "Alt+Maiusc+F")
            };
            ui.label(small(tf!(
                "On a login page click Scrigno's icon in the browser's toolbar, or press {keys}.",
                "Su una pagina di accesso premi l'icona di Scrigno nella barra del browser, oppure {keys}."
            )));
            ui.label(small(t!(
                "To save a login, type it in the page and do the same before you send it. Where a site asks for a new \
                 password, Scrigno can make it.",
                "Per salvare un login, scrivilo nella pagina e fai lo stesso prima di inviarlo. Dove un sito chiede una \
                 password nuova, può crearla Scrigno."
            )));
            ui.label(small(t!(
                "For a passkey do the same first, then press the site's own button.",
                "Per una passkey fai prima lo stesso, poi premi il pulsante del sito."
            )));
        }
        if !st.browser_enabled {
            // switched off, but still told where Scrigno is: this is where that is undone
            for b in view.found.iter().filter(|b| b.state == State::On) {
                browser_row(ui, b, &mut choice);
            }
        }
        if !view.recent.is_empty() {
            heading(ui, t!("Recent requests", "Richieste recenti"));
            for a in &view.recent {
                ui.horizontal(|ui| {
                    ui.label(small(fmt_time(a.time)));
                    ui.label(RichText::new(&a.process).family(semibold()).color(ink()));
                    ui.label(RichText::new(&a.key).color(ink()));
                    ui.label(RichText::new(a.outcome_text()).color(if a.allowed() { good() } else { danger() }));
                });
                ui.label(small(format!("    {}", a.detail)).size(11.0));
            }
        }
    });
    choice
}

fn browser_row(ui: &mut egui::Ui, b: &Found, choice: &mut Choice) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(b.name).color(ink()));
        match b.state {
            State::On => {
                pill(ui, Tone::Ok, t!("Connected", "Collegato"));
            }
            State::Elsewhere => {
                pill(
                    ui,
                    Tone::Warn,
                    t!(
                        "Connected to another copy of Scrigno",
                        "Collegato a un'altra copia di Scrigno"
                    ),
                );
            }
            State::Unsupported => {
                ui.label(small(t!(
                    "not supported: this package cannot talk to other programs",
                    "non supportato: questo pacchetto non può parlare con altri programmi"
                )));
            }
            State::Off => {}
        }
        if let Some(other) = b.shares {
            ui.label(small(tf!("together with {other}", "insieme a {other}")));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.push_id(b.name, |ui| match b.state {
                State::On => {
                    if tonal_button(ui, None, t!("Disconnect", "Scollega")).clicked() {
                        choice.connect = Some((b.name, false));
                    }
                }
                State::Off | State::Elsewhere => {
                    if tonal_button(ui, None, t!("Connect", "Collega")).clicked() {
                        choice.connect = Some((b.name, true));
                    }
                }
                State::Unsupported => {}
            });
        });
    });
}
