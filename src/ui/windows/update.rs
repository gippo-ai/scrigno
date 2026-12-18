//! The window that offers a new version: release notes, then download and install, then restart.

use crate::ui::App;
use crate::ui::theme::{danger, ink, muted, semibold};
use crate::ui::updates::Phase;
use crate::ui::widgets::{primary_button, text_button};
use eframe::egui::{self, RichText};

/// What the person chose in the window.
enum Choice {
    None,
    Install,
    Later,
    Restart,
    Close,
}

impl App {
    pub(in crate::ui) fn update_window(&mut self, ctx: &egui::Context) {
        if !self.updates.window {
            return;
        }
        let editing = self.draft.as_ref().is_some_and(|d| d.has_changes());
        let mut choice = Choice::None;
        let mut open = true;
        let title = |s: &str| RichText::new(s).size(18.0).family(semibold()).color(ink());
        let note = |s: &str| RichText::new(s).size(12.0).color(muted());
        egui::Window::new(t!("Update", "Aggiornamento"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(460.0);
                self.updates.with(|phase| match phase {
                    Phase::Available(r) => {
                        ui.label(title(&tf!(
                            "Scrigno {} is available",
                            "È disponibile Scrigno {}",
                            r.version
                        )));
                        let current = crate::update::Version::current();
                        ui.label(note(&tf!("You have version {current}.", "Hai la versione {current}.")));
                        ui.add_space(12.0);
                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            for (i, (heading, line)) in readable_notes(&r.notes).into_iter().enumerate() {
                                if heading {
                                    if i > 0 {
                                        ui.add_space(8.0);
                                    }
                                    ui.label(RichText::new(line).family(semibold()).color(ink()));
                                } else {
                                    ui.label(RichText::new(line).color(ink()));
                                }
                            }
                        });
                        ui.add_space(12.0);
                        ui.label(note(t!(
                            "Before anything is changed, the download is checked against the signature of Scrigno's \
                             release key, which is built into this program.",
                            "Prima di cambiare qualsiasi cosa, il download viene verificato con la firma della chiave \
                             delle release di Scrigno, incorporata in questo programma."
                        )));
                        ui.label(note(&r.page));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if primary_button(ui, t!("Install", "Installa")).clicked() {
                                choice = Choice::Install;
                            }
                            if text_button(ui, t!("Later", "Più tardi")).clicked() {
                                choice = Choice::Later;
                            }
                        });
                    }
                    Phase::Downloading { read, total } => {
                        ui.label(title(t!("Downloading the update", "Download dell'aggiornamento")));
                        ui.add_space(12.0);
                        let fraction = if *total > 0 { *read as f32 / *total as f32 } else { 0.0 };
                        ui.add(egui::ProgressBar::new(fraction.clamp(0.0, 1.0)).show_percentage());
                        ui.add_space(6.0);
                        ui.label(note(t!(
                            "You can close this window: the download goes on.",
                            "Puoi chiudere questa finestra: il download continua."
                        )));
                    }
                    Phase::Installed(_) => {
                        ui.label(title(t!("Update installed", "Aggiornamento installato")));
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(t!(
                                "The new version starts the next time Scrigno opens. Restart now to use it: the vault \
                             locks, as it does when you quit.",
                                "La nuova versione parte alla prossima apertura di Scrigno. Riavvia ora per usarla: \
                             l'archivio si blocca, come quando esci."
                            ))
                            .color(ink()),
                        );
                        if editing {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(t!(
                                    "Save or discard the item you are editing first.",
                                    "Prima salva o annulla l'elemento che stai modificando."
                                ))
                                .size(12.0)
                                .color(danger()),
                            );
                        }
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            let restart =
                                ui.add_enabled_ui(!editing, |ui| primary_button(ui, t!("Restart now", "Riavvia ora")));
                            if restart.inner.clicked() {
                                choice = Choice::Restart;
                            }
                            if text_button(ui, t!("Later", "Più tardi")).clicked() {
                                choice = Choice::Close;
                            }
                        });
                    }
                    Phase::Failed(why) => {
                        ui.label(title(t!("Update not installed", "Aggiornamento non installato")));
                        ui.add_space(8.0);
                        ui.label(RichText::new(crate::textsafe::short(why, 400)).color(ink()));
                        ui.add_space(14.0);
                        if primary_button(ui, t!("Close", "Chiudi")).clicked() {
                            choice = Choice::Close;
                        }
                    }
                    Phase::Idle | Phase::Checking | Phase::UpToDate => choice = Choice::Close,
                });
            });
        if !open && matches!(choice, Choice::None) {
            // the window's own close button: "later" for an offer, otherwise just close
            choice = if self.updates.with(|p| matches!(p, Phase::Available(_))) {
                Choice::Later
            } else {
                Choice::Close
            };
        }
        match choice {
            Choice::None => {}
            Choice::Install => self.updates.install(ctx),
            Choice::Later => self.updates.later(),
            Choice::Close => self.updates.window = false,
            Choice::Restart => match self.updates.relaunch() {
                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.toast(e),
            },
        }
    }
}

/// Release notes as semantic-release writes them (Markdown), as plain lines: `(true, _)` for a section heading. The
/// version heading is left out (the window title says it), links keep their text, commit references go. Every line
/// goes through `textsafe`: the notes come from the network.
pub(crate) fn readable_notes(markdown: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    for line in markdown.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with("## ") || line.starts_with("# ") {
            continue;
        }
        let (heading, text) = match line.strip_prefix("### ") {
            Some(h) => (true, h.to_string()),
            None => {
                let bullet = line.strip_prefix("* ").or_else(|| line.strip_prefix("- "));
                (
                    false,
                    bullet.map(|b| format!("• {b}")).unwrap_or_else(|| line.to_string()),
                )
            }
        };
        let text = without_links(&text).replace("**", "");
        let text = crate::textsafe::short(text.trim(), 300);
        if !text.is_empty() {
            out.push((heading, text));
        }
        if out.len() >= 200 {
            break;
        }
    }
    out
}

/// `[text](url)` becomes `text`; a link wrapped in parentheses, ` ([abc1234](url))` (a commit), goes entirely.
fn without_links(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let Some(mid) = rest[open..].find("](").map(|i| open + i) else {
            break;
        };
        let Some(close) = rest[mid..].find(')').map(|i| mid + i) else {
            break;
        };
        let text = &rest[open + 1..mid];
        let before = &rest[..open];
        let after = &rest[close + 1..];
        if let (Some(b), Some(a)) = (before.strip_suffix(" ("), after.strip_prefix(')')) {
            out.push_str(b);
            rest = a;
        } else {
            out.push_str(before);
            out.push_str(text);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_release_notes_read_as_plain_lines() {
        let md = "## [0.5.0](https://github.com/gippo-ai/scrigno/compare/v0.4.0...v0.5.0) (2026-12-17)\n\n\
                  ### Features\n\n\
                  * redesign the interface ([b685c92](https://github.com/gippo-ai/scrigno/commit/b685c92))\n\n\
                  ### Bug Fixes\n\n\
                  * **crypto:** bound untrusted KDF fields ([08a9e16](https://github.com/x/commit/08a9e16))\n\
                  * see [the docs](https://example.com/docs) for more\n";
        assert_eq!(
            readable_notes(md),
            vec![
                (true, "Features".to_string()),
                (false, "• redesign the interface".to_string()),
                (true, "Bug Fixes".to_string()),
                (false, "• crypto: bound untrusted KDF fields".to_string()),
                (false, "• see the docs for more".to_string()),
            ]
        );
    }

    #[test]
    fn control_characters_in_the_notes_are_made_visible() {
        let lines = readable_notes("* a\u{202e}b\u{7}c");
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].1.contains('\u{202e}') && !lines[0].1.contains('\u{7}'));
    }

    mod hostile_input {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn any_notes_are_read_without_panicking(md in ".{0,300}") {
                let lines = readable_notes(&md);
                prop_assert!(lines.len() <= 200);
            }

            #[test]
            fn link_removal_never_panics(s in "[\\[\\]\\(\\) a-z]{0,60}") {
                let _ = without_links(&s);
            }
        }
    }
}
