//! The draft editor.

use super::ssh_editor::ssh_editor;
use crate::browser::address::Address;
use crate::generator;
use crate::ui::App;
use crate::ui::detail::field_row::sentence_case;
use crate::ui::icons::Icon;
use crate::ui::secret::SecretUi;
use crate::ui::state::GenTarget;
use crate::ui::theme::{danger, muted, semibold, strength_color};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{combo_box, icon_button, item_icon, primary_icon_button, strength_bar, tonal_button};
use crate::vault::{Category, Field, FieldKind};
use eframe::egui::{self, Align, Layout, RichText};

fn kind_label(k: FieldKind) -> &'static str {
    match k {
        FieldKind::Text => t!("Text", "Testo"),
        FieldKind::Concealed => t!("Hidden", "Nascosto"),
        FieldKind::Url => t!("Web address", "Indirizzo web"),
        FieldKind::Email => "Email",
        FieldKind::Phone => t!("Phone", "Telefono"),
        FieldKind::MonthYear => t!("Month/year", "Mese/anno"),
    }
}

impl App {
    pub(super) fn edit_pane(&mut self, ui: &mut egui::Ui) {
        let vaults: Vec<(String, String)> = self
            .data()
            .map(|d| d.vaults.iter().map(|v| (v.id.clone(), v.name.clone())).collect())
            .unwrap_or_default();
        let mut save = false;
        let mut cancel = false;
        let mut open_gen = false;
        let mut toggle_pw = false;
        // the password is hidden while editing, like everywhere else, unless the person chose to see passwords
        let reveal_pw = self.data().is_some_and(|d| d.settings.reveal_passwords) || self.revealed.contains("edit-pw");
        let browser_on = self.data().is_some_and(|d| d.settings.browser_enabled);
        let Some(d) = self.draft.as_mut() else { return };
        let cat = d.item.category;
        ui.horizontal(|ui| {
            let title_w = (ui.available_width() - 58.0 - 14.0 - 250.0).clamp(160.0, 520.0);
            item_icon(ui, cat, &d.item.title, 52.0);
            ui.vertical(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut d.item.title)
                        .hint_text(cat.label())
                        .font(egui::FontId::new(20.0, semibold()))
                        .desired_width(title_w),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tf!("{} in the vault", "{} nell'archivio", cat.label())).color(muted()));
                    let current = vaults
                        .iter()
                        .find(|v| v.0 == d.item.vault)
                        .map(|v| v.1.clone())
                        .unwrap_or_default();
                    combo_box("vault").selected_text(current).show_ui(ui, |ui| {
                        for (id, name) in &vaults {
                            ui.selectable_value(&mut d.item.vault, id.clone(), name);
                        }
                    });
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if primary_icon_button(ui, Icon::Check, t!("Save", "Salva")).clicked() {
                    save = true;
                }
                if tonal_button(ui, None, t!("Cancel", "Annulla")).clicked() {
                    cancel = true;
                }
            });
        });
        ui.add_space(12.0);
        let scroll = egui::ScrollArea::vertical().id_salt("edit").show(ui, |ui| {
            let w = ui.available_width().min(640.0);
            let label = |ui: &mut egui::Ui, t: &str| {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(sentence_case(t))
                        .size(12.0)
                        .family(semibold())
                        .color(muted()),
                );
            };
            if cat == Category::Login {
                label(ui, t!("username", "nome utente"));
                ui.add(egui::TextEdit::singleline(&mut d.item.username).desired_width(w));
            }
            if cat.has_password() {
                label(ui, "password");
                ui.horizontal(|ui| {
                    ui.secret_edit(
                        egui::TextEdit::singleline(&mut d.item.password)
                            .password(!reveal_pw)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(w - 196.0),
                    );
                    let (icon, tip) = if reveal_pw {
                        (Icon::EyeOff, t!("Hide", "Nascondi"))
                    } else {
                        (Icon::Eye, t!("Show", "Mostra"))
                    };
                    if icon_button(ui, icon, tip).clicked() {
                        toggle_pw = true;
                    }
                    if tonal_button(ui, Some(Icon::Dices), t!("Generate…", "Genera…")).clicked() {
                        open_gen = true;
                    }
                });
                if !d.item.password.is_empty() {
                    let (st, pct) = generator::strength_of(&d.item.password);
                    ui.horizontal(|ui| {
                        strength_bar(ui, st, pct, 160.0);
                        ui.label(RichText::new(st.label()).size(12.0).color(strength_color(st)));
                    });
                }
            }
            if cat == Category::Login {
                label(ui, t!("one-time code", "codice monouso"));
                ui.label(
                    RichText::new(t!(
                        "otpauth:// address or secret key",
                        "Indirizzo otpauth:// o chiave segreta"
                    ))
                    .size(12.0)
                    .color(muted()),
                );
                ui.secret_edit(
                    egui::TextEdit::singleline(&mut d.item.otp)
                        .desired_width(w)
                        .hint_text("otpauth://totp/…"),
                );
                if !d.item.otp.trim().is_empty() && crate::totp::Totp::parse(&d.item.otp).is_none() {
                    ui.label(
                        RichText::new(t!("Not a valid code", "Codice non valido"))
                            .size(12.0)
                            .color(danger()),
                    );
                }
                label(ui, t!("websites", "siti web"));
                let mut remove = None;
                for (n, u) in d.item.urls.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(u)
                                .desired_width(w - 48.0)
                                .hint_text("https://"),
                        );
                        if icon_button(ui, Icon::Close, t!("Remove", "Rimuovi")).clicked() {
                            remove = Some(n);
                        }
                    });
                }
                if browser_on && d.item.urls.iter().any(|u| !u.trim().is_empty() && Address::saved(u).is_none()) {
                    ui.label(
                        RichText::new(t!(
                            "The browser will not fill in on an address it cannot read: write it like https://example.com, \
                             with the xn-- form for accented letters.",
                            "Il browser non compila su un indirizzo che non sa leggere: scrivilo come https://esempio.it, \
                             con la forma xn-- per le lettere accentate."
                        ))
                        .size(12.0)
                        .color(muted()),
                    );
                }
                if let Some(n) = remove {
                    d.item.urls.remove(n);
                }
                if tonal_button(ui, Some(Icon::Plus), t!("Add website", "Aggiungi sito web")).clicked() {
                    d.item.urls.push(String::new());
                }
            }
            if cat == Category::SshKey {
                ssh_editor(ui, d, w);
            }
            let mut remove_field = None;
            for (n, f) in d.item.fields.iter_mut().enumerate() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut f.label)
                            .desired_width(200.0)
                            .text_color(muted()),
                    );
                    combo_box(("kind", n))
                        .selected_text(kind_label(f.kind))
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for k in [
                                FieldKind::Text,
                                FieldKind::Concealed,
                                FieldKind::Url,
                                FieldKind::Email,
                                FieldKind::Phone,
                                FieldKind::MonthYear,
                            ] {
                                ui.selectable_value(&mut f.kind, k, kind_label(k));
                            }
                        });
                    if icon_button(ui, Icon::Close, t!("Remove the field", "Rimuovi il campo")).clicked() {
                        remove_field = Some(n);
                    }
                });
                if f.kind == FieldKind::Concealed {
                    // masked while editing too, as in the item view, with its own eye
                    let shown = d.shown_fields.contains(&n);
                    ui.horizontal(|ui| {
                        ui.secret_edit(
                            egui::TextEdit::singleline(&mut f.value)
                                .password(!shown)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(w - 44.0),
                        );
                        let (icon, tip) = if shown {
                            (Icon::EyeOff, t!("Hide", "Nascondi"))
                        } else {
                            (Icon::Eye, t!("Show", "Mostra"))
                        };
                        if icon_button(ui, icon, tip).clicked() && !d.shown_fields.remove(&n) {
                            d.shown_fields.insert(n);
                        }
                    });
                } else {
                    let mut te = egui::TextEdit::singleline(&mut f.value).desired_width(w);
                    if f.kind == FieldKind::MonthYear {
                        te = te.hint_text(t!("MM/YYYY", "MM/AAAA"));
                    }
                    ui.secret_edit(te);
                }
            }
            if let Some(n) = remove_field {
                d.item.fields.remove(n);
                // the indices moved: every field starts masked again
                d.shown_fields.clear();
            }
            ui.add_space(6.0);
            if tonal_button(ui, Some(Icon::Plus), t!("Add field", "Aggiungi campo")).clicked() {
                d.item.fields.push(Field {
                    label: t!("new field", "nuovo campo").into(),
                    value: String::new(),
                    kind: FieldKind::Text,
                });
            }
            label(ui, t!("notes", "note"));
            ui.secret_edit(
                egui::TextEdit::multiline(&mut d.item.notes)
                    .desired_width(w)
                    .desired_rows(4),
            );
            label(ui, t!("tags (comma separated)", "tag (separati da virgola)"));
            ui.add(egui::TextEdit::singleline(&mut d.tags_text).desired_width(w));
            ui.add_space(6.0);
            check_box(ui, &mut d.item.favorite, t!("Favorite", "Preferito"));
        });
        if open_gen {
            self.gen_open = true;
            self.gen_target = GenTarget::DraftPassword;
            self.regenerate();
        }
        crate::ui::paint::scroll_fade(ui, &scroll);
        if toggle_pw && !self.revealed.remove("edit-pw") {
            self.revealed.insert("edit-pw".into());
        }
        if cancel || save {
            self.revealed.remove("edit-pw");
        }
        if cancel {
            self.draft = None;
        }
        if save {
            self.commit_draft();
        }
    }
}
