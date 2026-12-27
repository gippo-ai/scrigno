//! What merging another copy of the vault would do, before it is done.

use crate::textsafe::short;
use crate::ui::App;
use crate::ui::merge::Offer;
use crate::ui::theme::{danger, ink, muted, semibold};
use crate::ui::widgets::{primary_button, tonal_button};
use eframe::egui::{self, RichText};

/// How many names are written out under each heading.
const NAMES: usize = 5;

/// The names under a heading: the first few, and how many more there are.
fn names(all: &[String]) -> String {
    let untitled = |t: &String| match t.trim() {
        "" => t!("Untitled", "Senza titolo").to_string(),
        _ => short(t, 40),
    };
    let mut text = all.iter().take(NAMES).map(untitled).collect::<Vec<_>>().join(", ");
    if all.len() > NAMES {
        text += &tf!(" and {} more", " e altri {}", all.len() - NAMES);
    }
    text
}

fn contents(ui: &mut egui::Ui, offer: &Offer) {
    let small = |text: String| RichText::new(text).size(12.0).color(muted());
    ui.label(
        RichText::new(if offer.conflict {
            t!(
                "While this vault was open, its file was changed by another computer or program. Nothing was overwritten. \
                 The two can be merged:",
                "Mentre questo archivio era aperto, il suo file è stato modificato da un altro computer o programma. Non è \
                 stato sovrascritto nulla. I due si possono unire:"
            )
        } else {
            t!(
                "This is a copy of the vault that is open. Merging the two does this:",
                "È una copia dell'archivio aperto. Unendo le due succede questo:"
            )
        })
        .color(ink()),
    );
    ui.add_space(6.0);
    let p = &offer.preview;
    let mut part = |heading: &str, all: &[String]| {
        if !all.is_empty() {
            ui.label(
                RichText::new(format!("{heading} ({})", all.len()))
                    .family(semibold())
                    .color(ink()),
            );
            ui.label(small(names(all)));
            ui.add_space(4.0);
        }
    };
    part(t!("Added here", "Aggiunti qui"), &p.added);
    part(
        t!(
            "Changed last in the other copy, whose version is taken",
            "Modificati per ultimi nell'altra copia: vale la sua versione"
        ),
        &p.replaced,
    );
    part(
        t!(
            "Changed last here: this version stays",
            "Modificati per ultimi qui: resta questa versione"
        ),
        &p.kept,
    );
    part(
        t!(
            "Deleted in the other copy: they go",
            "Eliminati nell'altra copia: spariscono"
        ),
        &p.removed,
    );
    match p.vaults {
        0 => {}
        1 => {
            _ = ui.label(small(
                t!(
                    "1 vault added, renamed or deleted",
                    "1 archivio aggiunto, rinominato o eliminato"
                )
                .into(),
            ))
        }
        n => {
            _ = ui.label(small(tf!(
                "{n} vaults added, renamed or deleted",
                "{n} archivi aggiunti, rinominati o eliminati"
            )))
        }
    }
    if !p.changes {
        ui.label(
            RichText::new(t!(
                "The other copy has nothing that is not here already.",
                "Nell'altra copia non c'è niente che non sia già qui."
            ))
            .color(ink()),
        );
    }
    ui.label(small(
        t!(
            "Passwords and passkeys of the version that is not taken are kept in the item. What was there before is kept in \
             files named vault.scrigno.before-merge-… beside the vault.",
            "Le password e le passkey della versione scartata restano nell'elemento. Quello che c'era prima viene \
             conservato in file di nome vault.scrigno.before-merge-… accanto all'archivio."
        )
        .into(),
    ));
}

impl App {
    pub(in crate::ui) fn merge_window(&mut self, ctx: &egui::Context) {
        // an item being edited would be saved over what the merge brings
        let editing = self.draft.is_some();
        let Some(offer) = self.merge.offer.as_ref().filter(|_| self.session.is_some()) else {
            return;
        };
        let (mut merge, mut cancel, mut open) = (false, false, true);
        let title = if offer.conflict {
            t!(
                "The vault was changed elsewhere",
                "L'archivio è stato modificato altrove"
            )
        } else {
            t!("Merge a copy", "Unisci una copia")
        };
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(480.0);
                contents(ui, offer);
                if editing {
                    ui.label(
                        RichText::new(t!(
                            "An item is being edited: save it or cancel before merging.",
                            "Stai modificando un elemento: salvalo o annulla prima di unire."
                        ))
                        .color(danger()),
                    );
                }
                if let Some(e) = &offer.error {
                    ui.label(RichText::new(tf!("Not merged: {e}", "Non unite: {e}")).color(danger()));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let useful = !editing && (offer.conflict || offer.preview.changes);
                    let go = ui.add_enabled_ui(useful, |ui| primary_button(ui, t!("Merge", "Unisci")));
                    merge = useful && go.inner.clicked();
                    cancel = tonal_button(ui, None, t!("Not now", "Non ora")).clicked();
                });
            });
        if merge {
            self.accept_merge();
        } else if cancel || !open {
            self.refuse_merge();
        }
    }
}
