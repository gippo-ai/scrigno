//! The selected item, read-only, with its actions.

use super::issue_banner::issue_banner;
use crate::generator;
use crate::ssh::agent;
use crate::time::{fmt_time, now};
use crate::ui::App;
use crate::ui::detail::field_row::{field_group, row_ends};
use crate::ui::icons::Icon;
use crate::ui::paint::{self, Stop};
use crate::ui::secret::SecretText;
use crate::ui::state::ExportState;
use crate::ui::theme::{accent, danger, good, ink, line, muted, pal, semibold, strength_color};
use crate::ui::widgets::{
    Tone, danger_button, group_frame, icon_button, icon_button_tinted, item_icon, masked, pill, strength_bar,
    tonal_button,
};
use crate::ui::widgets::{check_box, shortcut};
use crate::vault::{Category, FieldKind, new_id};
use eframe::egui::{self, Align, Layout, Margin, RichText, Sense, Vec2};

enum Act {
    Restore,
    Purge,
    Edit,
    Fav,
    Archive,
    Duplicate,
    Trash,
}

impl App {
    pub(in crate::ui) fn detail_pane(&mut self, ui: &mut egui::Ui) {
        if self.draft.is_some() {
            self.edit_pane(ui);
            return;
        }
        let Some(id) = self.selected.clone() else {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.32);
                Icon::Shield.art(
                    ui.painter(),
                    ui.cursor().min + Vec2::new(ui.available_width() / 2.0, 24.0),
                    44.0,
                    false,
                );
                ui.add_space(64.0);
                ui.label(
                    RichText::new(t!("Select an item", "Seleziona un elemento"))
                        .size(18.0)
                        .family(semibold())
                        .color(ink()),
                );
                ui.label(
                    RichText::new(shortcut(t!(
                        "or press ⌘N to create one",
                        "oppure premi ⌘N per crearne uno nuovo"
                    )))
                    .color(muted()),
                );
            });
            return;
        };
        let Some(item) = self.item(&id).cloned() else {
            self.selected = None;
            return;
        };
        // what was revealed belongs to the item it was revealed on: another item starts hidden
        if self.revealed_for.as_deref() != Some(id.as_str()) {
            self.revealed.clear();
            self.revealed_for = Some(id.clone());
        }
        let vault_name = self.data().map(|d| d.vault_name(&item.vault)).unwrap_or_default();
        let in_agent = if self.shot.is_some() {
            // the check picture has no running agent; show the default-config result
            self.data()
                .map(|d| {
                    agent::select_keys(d, &agent::default_config(d))
                        .iter()
                        .position(|k| k.item_id == item.id)
                })
                .unwrap_or(None)
        } else {
            self.agent.with(|s| s.keys.iter().position(|k| k.item_id == item.id))
        };

        let mut act = None;
        let avail = ui.available_width();
        // on a narrow pane the actions go on a row of their own under the title
        let trashed = item.trashed_at.is_some();
        let narrow = avail < if trashed { 560.0 } else { 380.0 };
        let issues = self.item_issues(&id);
        let mut actions = |ui: &mut egui::Ui| {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if trashed {
                    if danger_button(ui, t!("Delete permanently", "Elimina definitivamente")).clicked() {
                        act = Some(Act::Purge);
                    }
                    if tonal_button(ui, Some(Icon::Rotate), t!("Restore", "Ripristina")).clicked() {
                        act = Some(Act::Restore);
                    }
                    return;
                }
                let more = icon_button(ui, Icon::More, t!("More actions", "Altre azioni"));
                egui::Popup::menu(&more)
                    .align(egui::RectAlign::BOTTOM_END)
                    .width(210.0)
                    .show(|ui| {
                        if ui
                            .button(if item.archived {
                                t!("Unarchive", "Togli dall'archivio")
                            } else {
                                t!("Archive", "Archivia")
                            })
                            .clicked()
                        {
                            act = Some(Act::Archive);
                            ui.close();
                        }
                        if ui.button(t!("Duplicate", "Duplica")).clicked() {
                            act = Some(Act::Duplicate);
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button(RichText::new(t!("Move to Trash", "Sposta nel cestino")).color(danger()))
                            .clicked()
                        {
                            act = Some(Act::Trash);
                            ui.close();
                        }
                    });
                if icon_button_tinted(ui, Icon::Pencil, t!("Edit", "Modifica"), Some(pal().accent_text)).clicked() {
                    act = Some(Act::Edit);
                }
                let (tint, tip) = if item.favorite {
                    (Some(pal().warn), t!("Remove from Favorites", "Rimuovi dai preferiti"))
                } else {
                    (None, t!("Add to Favorites", "Aggiungi ai preferiti"))
                };
                if icon_button_tinted(ui, Icon::Star, tip, tint).clicked() {
                    act = Some(Act::Fav);
                }
            });
        };
        ui.horizontal(|ui| {
            let actions_w = if trashed { 350.0 } else { 150.0 };
            let left_w = if narrow { avail } else { (avail - actions_w).max(120.0) };
            ui.allocate_ui_with_layout(Vec2::new(left_w, 62.0), Layout::left_to_right(Align::Min), |ui| {
                item_icon(ui, item.category, &item.title, 58.0);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(RichText::new(&item.title).size(24.0).family(semibold()).color(ink()))
                            .truncate(),
                    );
                    ui.horizontal(|ui| {
                        pill(ui, Tone::Neutral, item.category.label());
                        ui.label(RichText::new(&vault_name).color(muted()));
                    });
                });
            });
            if !narrow {
                actions(ui);
            }
        });
        if narrow {
            ui.add_space(4.0);
            actions(ui);
        }
        match act {
            Some(Act::Restore) => {
                if let Some(i) = self.item_mut(&id) {
                    i.trashed_at = None;
                }
                self.save();
            }
            Some(Act::Purge) => self.confirm_delete = Some(id.clone()),
            Some(Act::Edit) => {
                self.edit_item(&id);
                return;
            }
            Some(Act::Fav) => {
                if let Some(i) = self.item_mut(&id) {
                    i.favorite = !i.favorite;
                }
                self.save();
            }
            Some(Act::Archive) => {
                if let Some(i) = self.item_mut(&id) {
                    i.archived = !i.archived;
                }
                self.save();
            }
            Some(Act::Duplicate) => {
                let mut copy = item.clone();
                copy.id = new_id();
                copy.title = tf!("{} (copy)", "{} (copia)", item.title);
                copy.created = now();
                copy.updated = now();
                let nid = copy.id.clone();
                if let Some(s) = self.session.as_mut() {
                    s.data.items.push(copy);
                }
                self.selected = Some(nid);
                self.save();
            }
            Some(Act::Trash) => {
                if let Some(i) = self.item_mut(&id) {
                    i.trashed_at = Some(now());
                }
                self.selected = None;
                self.save();
                return;
            }
            None => {}
        }
        ui.add_space(14.0);

        let mut edit_now = false;
        let scroll = egui::ScrollArea::vertical().id_salt("detail").show(ui, |ui| {
            if !issues.is_empty() && !trashed {
                edit_now = issue_banner(ui, &issues);
            }
            field_group(ui, |ui| {
                if item.category == Category::Login {
                    self.field_row(ui, "user", t!("username", "nome utente"), &item.username, false, false);
                }
                if item.category.has_password() {
                    self.field_row(ui, "pw", "password", &item.password, true, true);
                    if !item.password.is_empty() {
                        let (st, pct) = generator::strength_of(&item.password);
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            strength_bar(ui, st, pct, 140.0);
                            ui.label(RichText::new(st.label()).size(12.0).family(semibold()).color(strength_color(st)));
                        });
                        ui.add_space(8.0);
                    }
                }
                if let Some(t) = crate::totp::Totp::parse(&item.otp) {
                    let (code, left) = t.now();
                    let mut copy = false;
                    let row = egui::Frame::new().inner_margin(Margin::symmetric(18, 10)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.add_space(2.0);
                                ui.label(RichText::new(t!("One-time code", "Codice monouso")).size(12.0).family(semibold()).color(muted()));
                                ui.label(RichText::new(crate::totp::group(&code)).monospace().size(20.0).color(ink()));
                                ui.add_space(2.0);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(ui, Icon::Copy, t!("Copy one-time code", "Copia codice monouso")).clicked() {
                                    copy = true;
                                }
                                // the code changes every period: the ring is the time left, and turns red at the end
                                let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                                let color = if left <= 5 { danger() } else { accent() };
                                let share = left as f32 / t.period as f32;
                                let stops = [Stop(0.0, color), Stop(1.0, color)];
                                paint::ring(ui.painter(), rect.center(), 15.0, 3.5, share, line(), &stops);
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    left.to_string(),
                                    egui::FontId::new(11.0, semibold()),
                                    muted(),
                                );
                            });
                        });
                    });
                    row_ends(ui, row.response.rect.bottom());
                    if copy {
                        let ctx = ui.ctx().clone();
                        self.copy(&ctx, &code, t!("One-time code", "Codice monouso"));
                    }
                }
                for (n, f) in item.fields.iter().enumerate() {
                    let concealed = f.kind == FieldKind::Concealed;
                    self.field_row(ui, &format!("f{n}"), &f.label.to_lowercase(), &f.value, concealed, concealed);
                }
                if let Some(ssh) = &item.ssh {
                    let private = t!("private key", "chiave privata");
                    self.field_row(ui, "sshpriv", private, &ssh.private_key, true, true);
                    self.field_row(ui, "sshpub", t!("public key", "chiave pubblica"), &ssh.public_key, false, true);
                    self.field_row(ui, "sshfp", t!("fingerprint", "impronta digitale"), &ssh.fingerprint, false, true);
                    self.field_row(ui, "sshtype", t!("key type", "tipo di chiave"), &ssh.key_type, false, false);
                }
            });

            self.cli_access_row(ui, &item);

            let mut set_confirm: Option<bool> = None;
            if let Some(ssh) = &item.ssh {
                ui.add_space(10.0);
                let mut copy_pub = false;
                ui.horizontal_wrapped(|ui| {
                    if tonal_button(ui, Some(Icon::Copy), t!("Copy public key", "Copia chiave pubblica")).clicked() {
                        copy_pub = true;
                    }
                    if tonal_button(ui, Some(Icon::Download), t!("Export", "Esporta")).clicked() {
                        let safe = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
                        let fname: String = item.title.to_lowercase().chars().map(safe).collect();
                        self.export = Some(ExportState {
                            item_id: item.id.clone(),
                            passphrase: SecretText::new(),
                            pkcs8: false,
                            output: String::new(),
                            file_name: format!("id_{fname}"),
                            message: None,
                        });
                    }
                    if tonal_button(ui, Some(Icon::Git), t!("Git commit signing", "Firma dei commit Git")).clicked() {
                        self.git_snippet_for = Some(item.id.clone());
                    }
                });
                if copy_pub {
                    let ctx = ui.ctx().clone();
                    self.copy(&ctx, &ssh.public_key, t!("Public key", "Chiave pubblica"));
                }
                ui.add_space(6.0);
                group_frame().inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| match in_agent {
                        Some(pos) => {
                            Icon::CircleCheck.show(ui, 17.0, good());
                            ui.label(
                                RichText::new(tf!(
                                    "Available in the SSH agent (number {} in the key order)",
                                    "Disponibile nell'agente SSH (posizione {} nell'ordine delle chiavi)",
                                    pos + 1
                                ))
                                    .color(good()),
                            );
                        }
                        None => {
                            Icon::CircleAlert.show(ui, 17.0, muted());
                            ui.label(
                                RichText::new(t!(
                                    "Not offered by the SSH agent: enable it in the agent's configuration file (SSH agent page).",
                                    "Non offerta dall'agente SSH: abilitala nel file di configurazione dell'agente (sezione Agente SSH)."
                                ))
                                    .color(muted()),
                            );
                        }
                    });
                    let mut confirm = ssh.confirm_each_use;
                    if check_box(ui, &mut confirm, t!("Ask for confirmation on every use of this key", "Chiedi conferma a ogni uso di questa chiave")).changed() {
                        set_confirm = Some(confirm);
                    }
                    ui.label(
                        RichText::new(t!(
                            "The approval is never remembered: useful for production keys.",
                            "L'autorizzazione non viene mai ricordata: utile per chiavi di produzione."
                        ))
                        .size(12.0)
                        .color(muted()),
                    );
                });
            }
            if let Some(v) = set_confirm {
                if let Some(ssh) = self.item_mut(&id).and_then(|i| i.ssh.as_mut()) {
                    ssh.confirm_each_use = v;
                }
                self.save();
            }

            if !item.urls.is_empty() {
                ui.add_space(12.0);
                field_group(ui, |ui| {
                    for (n, u) in item.urls.iter().enumerate() {
                        let label = if n == 0 {
                            t!("website", "sito web")
                        } else {
                            t!("other website", "sito web alternativo")
                        };
                        self.field_row(ui, &format!("u{n}"), label, u, false, false);
                    }
                });
            }
            if !item.notes.is_empty() {
                ui.add_space(12.0);
                group_frame().inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t!("Notes", "Note")).size(12.0).family(semibold()).color(muted()));
                    ui.label(RichText::new(&item.notes).color(ink()));
                });
            }
            if !item.tags.is_empty() {
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    for t in &item.tags {
                        pill(ui, Tone::Accent, &format!("# {t}"));
                    }
                });
            }
            if !item.password_history.is_empty() {
                ui.add_space(10.0);
                let mut copy: Option<String> = None;
                let history = tf!(
                    "Password history ({})",
                    "Cronologia password ({})",
                    item.password_history.len()
                );
                egui::CollapsingHeader::new(RichText::new(history).color(muted())).id_salt("pw-history").show(ui, |ui| {
                    for (n, (t, p)) in item.password_history.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(fmt_time(*t)).size(12.0).color(muted()));
                            let k = format!("h{n}");
                            let shown = self.revealed.contains(&k);
                            ui.label(RichText::new(if shown { p.clone() } else { masked(p) }).monospace().color(ink()));
                            let (icon, tip) = if shown {
                                (Icon::EyeOff, t!("Hide", "Nascondi"))
                            } else {
                                (Icon::Eye, t!("Show", "Mostra"))
                            };
                            if icon_button(ui, icon, tip).clicked() && !self.revealed.remove(&k) {
                                self.revealed.insert(k);
                            }
                            if icon_button(ui, Icon::Copy, t!("Copy", "Copia")).clicked() {
                                copy = Some(p.clone());
                            }
                        });
                    }
                });
                if let Some(p) = copy {
                    let ctx = ui.ctx().clone();
                    self.copy(&ctx, &p, t!("Previous password", "Password precedente"));
                }
            }
            ui.add_space(14.0);
            let dates = tf!(
                "Modified {}  ·  Created {}",
                "Modificato {}  ·  Creato {}",
                fmt_time(item.updated),
                fmt_time(item.created)
            );
            ui.label(RichText::new(dates).size(12.0).color(muted()));
        });
        paint::scroll_fade(ui.painter(), &scroll, pal().panel);
        if edit_now {
            self.edit_item(&id);
        }
    }
}
