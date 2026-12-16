//! The switch that lets the command line see one item, with the reference to use for it.

use crate::cli::reference::Reference;
use crate::ui::App;
use crate::ui::theme::{ink, muted, warn};
use crate::ui::widgets::check_box;
use crate::ui::widgets::group_frame;
use crate::ui::widgets::tonal_button;
use crate::vault::{Category, Item};
use eframe::egui::{self, Margin, RichText};

/// The field a script most likely wants from this kind of item.
fn suggested_field(item: &Item) -> String {
    match item.category {
        Category::SecureNote => "notes".into(),
        Category::ApiCredential | Category::CreditCard | Category::Identity => item
            .fields
            .first()
            .map(|f| f.label.to_lowercase())
            .unwrap_or_else(|| "notes".into()),
        _ => "password".into(),
    }
}

impl App {
    pub(in crate::ui) fn cli_access_row(&mut self, ui: &mut egui::Ui, item: &Item) {
        if item.category == Category::SshKey {
            return;
        }
        let globally_on = self.data().is_some_and(|d| d.settings.cli_enabled);
        let vault = self.data().map(|d| d.vault_name(&item.vault)).unwrap_or_default();
        let mut on = item.cli_access;
        let mut copy: Option<String> = None;
        ui.add_space(10.0);
        group_frame().inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            check_box(
                ui,
                &mut on,
                t!("Allow command-line access", "Consenti l'accesso da riga di comando"),
            );
            if on {
                let reference = Reference {
                    vault,
                    item: item.title.clone(),
                    field: suggested_field(item),
                }
                .to_string();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&reference).monospace().size(12.0).color(ink()));
                    if tonal_button(ui, None, t!("Copy reference", "Copia riferimento")).clicked() {
                        copy = Some(reference.clone());
                    }
                });
                if !globally_on {
                    ui.label(
                        RichText::new(t!(
                            "The command line is off: turn it on in Settings → Command line.",
                            "La riga di comando è disattivata: attivala in Impostazioni → Riga di comando."
                        ))
                            .size(12.0)
                            .color(warn()),
                    );
                }
            }
            ui.label(
                RichText::new(t!(
                    "Every request must be approved in Scrigno's window. One-time codes come out as the code, never the seed.",
                    "Ogni richiesta va approvata nella finestra di Scrigno. I codici monouso escono come codice, mai come seme."
                ))
                .size(12.0)
                .color(muted()),
            );
        });
        if on != item.cli_access {
            if let Some(i) = self.item_mut(&item.id) {
                i.cli_access = on;
            }
            self.save();
        }
        if let Some(text) = copy {
            let ctx = ui.ctx().clone();
            self.copy(&ctx, &text, t!("Reference", "Riferimento"));
        }
    }
}
