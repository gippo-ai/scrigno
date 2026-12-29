//! The selected item, read-only, with its actions.

use super::issue_banner::issue_banner;
use crate::generator;
use crate::ssh::agent;
use crate::time::{fmt_time, now};
use crate::ui::App;
use crate::ui::detail::field_row::{LABEL_W, field_group, labelled_row};
use crate::ui::icons::Icon;
use crate::ui::paint::{self, Stop};
use crate::ui::secret::SecretText;
use crate::ui::state::{Doomed, ExportState};
use crate::ui::theme::{accent, danger, good, ink, line, muted, pal, semibold, strength_color};
use crate::ui::widgets::{
    ROW_RADIUS, Tone, danger_button, group_frame, icon_button, icon_button_tinted, masked, paint_chip, paint_well,
    paint_well_icon, pill, strength_bar, tonal_button,
};
use crate::ui::widgets::{check_box, shortcut};
use crate::vault::{Attachment, Category, FieldKind, MAX_TOTAL, no_room};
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
                let side = (ui.available_height() * 0.5).clamp(140.0, 280.0);
                ui.add_space(((ui.available_height() - side - 70.0) * 0.42).max(0.0));
                let (well, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), side), Sense::hover());
                paint_well_icon(ui.painter(), well, ROW_RADIUS + 4.0, side * 0.17, Icon::Shield);
                ui.add_space(18.0);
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
        let trashed = item.trashed_at.is_some();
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
        // the head of the item: a well with the item's tile on a raised chip, the actions in its corner, and under it
        // the title with what kind of thing this is and where it is kept
        // (in a low window the well is a band: the fields are what the person came for, and must not start half-way down)
        let low = ui.ctx().content_rect().height() < 700.0;
        let (height, chip) = if low { (64.0, 23.0) } else { (116.0, 34.0) };
        let (well, _) = ui.allocate_exact_size(Vec2::new(avail, height), Sense::hover());
        paint_well(ui.painter(), well, ROW_RADIUS + 4.0, well.center(), chip);
        paint_chip(ui.painter(), well.center(), chip);
        let tile = egui::Rect::from_center_size(well.center(), Vec2::splat(if low { 28.0 } else { 40.0 }));
        crate::ui::widgets::paint_icon(ui.painter(), tile, item.category, &item.title);
        if !trashed {
            let corner = egui::Rect::from_min_max(
                egui::pos2(well.right() - 140.0, well.top() + 8.0),
                egui::pos2(well.right() - 8.0, well.top() + 46.0),
            );
            actions(&mut ui.new_child(egui::UiBuilder::new().max_rect(corner)));
        }
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            let size = if low { 19.0 } else { 22.0 };
            ui.add(egui::Label::new(RichText::new(&item.title).size(size).family(semibold()).color(ink())).truncate());
            let kind = format!("{}  ·  {vault_name}", item.category.label());
            ui.label(RichText::new(kind).size(13.0).color(muted()));
        });
        if trashed {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - 360.0) / 2.0).max(0.0));
                actions(ui);
            });
        }
        match act {
            Some(Act::Restore) => {
                if let Some(i) = self.item_mut(&id) {
                    i.trashed_at = None;
                }
                self.save();
            }
            Some(Act::Purge) => self.confirm_delete = Some(Doomed::Item(id.clone())),
            // a warning first: sites go on expecting a passkey after it is gone
            Some(Act::Trash) if !item.passkeys.is_empty() => self.confirm_delete = Some(Doomed::Item(id.clone())),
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
                if !item.archived && !item.passkeys.is_empty() {
                    self.toast(t!(
                        "Its passkeys do not sign in while it is in the archive",
                        "Le sue passkey non fanno accedere finché è nell'archivio"
                    ));
                }
            }
            Some(Act::Duplicate) => {
                let files: usize = item.attachments.iter().map(Attachment::size).sum();
                if files > 0 && self.data().is_some_and(|d| d.attached() + files > MAX_TOTAL) {
                    self.toast(no_room());
                    return;
                }
                let copy = item.duplicate();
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
        ui.add_space(if low { 10.0 } else { 16.0 });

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
                            // under the value: in the value's column where there is one
                            let wide = ui.available_width() >= 380.0;
                            ui.add_space(if wide { 16.0 + LABEL_W + 8.0 } else { 16.0 });
                            strength_bar(ui, st, pct, 140.0);
                            ui.label(RichText::new(st.label()).size(12.0).family(semibold()).color(strength_color(st)));
                        });
                        ui.add_space(8.0);
                    }
                }
                if let Some(t) = crate::totp::Totp::parse(&item.otp) {
                    let (code, left) = t.now();
                    let mut copy = false;
                    labelled_row(
                        ui,
                        t!("One-time code", "Codice monouso"),
                        80.0,
                        |ui| {
                            ui.label(RichText::new(crate::totp::group(&code)).monospace().size(18.0).color(ink()));
                        },
                        |ui| {
                            if icon_button(ui, Icon::Copy, t!("Copy one-time code", "Copia codice monouso")).clicked() {
                                copy = true;
                            }
                            // the code changes every period: the ring is the time left, and turns red at the end
                            let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                            let color = if left <= 5 { danger() } else { accent() };
                            let share = left as f32 / t.period as f32;
                            let stops = [Stop(0.0, color), Stop(1.0, color)];
                            paint::ring(ui.painter(), rect.center(), 14.0, 3.0, share, line(), &stops);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                left.to_string(),
                                egui::FontId::new(11.0, semibold()),
                                muted(),
                            );
                        },
                    );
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

            self.passkey_rows(ui, &item);
            self.attachment_rows(ui, &item);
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
                group_frame().inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| match in_agent {
                        Some(pos) => {
                            Icon::CircleCheck.show(ui, 17.0, good());
                            let text = tf!(
                                "Available in the SSH agent (number {} in the key order)",
                                "Disponibile nell'agente SSH (posizione {} nell'ordine delle chiavi)",
                                pos + 1
                            );
                            ui.add(egui::Label::new(RichText::new(text).color(good())).wrap());
                        }
                        None => {
                            Icon::CircleAlert.show(ui, 17.0, muted());
                            let text = t!(
                                "Not offered by the SSH agent: enable it in the agent's configuration file (SSH agent \
                                 page).",
                                "Non offerta dall'agente SSH: abilitala nel file di configurazione dell'agente (sezione \
                                 Agente SSH)."
                            );
                            ui.add(egui::Label::new(RichText::new(text).color(muted())).wrap());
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
            self.key_servers_row(ui, &item);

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
                group_frame().inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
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
        paint::scroll_fade(ui, &scroll);
        if edit_now {
            self.edit_item(&id);
        }
    }
}
