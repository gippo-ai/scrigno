//! SSH agent page: status, offered keys, agent.toml editor, activity.

use super::page_title;
use crate::ssh::agent;
use crate::time::fmt_time;
use crate::ui::App;
use crate::ui::paint;
use crate::ui::state::Nav;
use crate::ui::theme::{code_bg, danger, good, ink, medium, muted, pal, semibold};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{
    ROW_RADIUS, RowState, Tone, card_frame, focus_color, paint_icon, paint_row_card, pill, primary_button, tonal_button,
};
use crate::vault::{Category, data_dir};
use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, StrokeKind, Vec2,
};

/// A command or a snippet to copy, on a recessed sheet: fixed-width, whole, wrapped where it must.
fn code_sheet(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(code_bg())
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).monospace().size(12.0).color(ink())).wrap());
        });
}

/// One key the agent offers, as a row-card: its place in the order, its name, and where it is kept. Returns whether it
/// was clicked (the page opens the item).
fn key_row(ui: &mut egui::Ui, place: usize, title: &str, detail: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{place}. {title}, {detail}")));
    let card = rect.shrink2(Vec2::new(0.0, 3.0));
    let p = ui.painter();
    let state = if resp.hovered() {
        RowState::Hovered
    } else {
        RowState::Rest
    };
    paint_row_card(p, card, state);
    if resp.has_focus() {
        p.rect_stroke(card, ROW_RADIUS, Stroke::new(2.0, focus_color()), StrokeKind::Inside);
    }
    let y = card.center().y;
    let number = FontId::new(13.0, medium());
    p.text(
        egui::pos2(card.left() + 22.0, y),
        Align2::CENTER_CENTER,
        place.to_string(),
        number,
        muted(),
    );
    let tile = egui::Rect::from_center_size(egui::pos2(card.left() + 58.0, y), Vec2::splat(32.0));
    paint_icon(p, tile, Category::SshKey, title);
    let x = tile.right() + 12.0;
    let room = card.right() - x - 14.0;
    let name = FontId::new(14.5, semibold());
    paint::text_clipped(p, egui::pos2(x, y - 9.0), Align2::LEFT_CENTER, title, name, ink(), room);
    let small = FontId::proportional(12.5);
    paint::text_clipped(
        p,
        egui::pos2(x, y + 9.0),
        Align2::LEFT_CENTER,
        detail,
        small,
        muted(),
        room,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

impl App {
    pub(in crate::ui) fn agent_page(&mut self, ui: &mut egui::Ui) {
        let Some(d) = self.data() else { return };
        // the vault the default agent.toml offers keys from
        let first_vault = d.vaults.first().map(|v| v.name.clone()).unwrap_or_default();
        let enabled = d.settings.ssh_agent_enabled;
        let shot = self.shot.is_some();
        let (running, err, keys, activity) = if shot {
            let k = agent::select_keys(d, &agent::default_config(d));
            (
                true,
                None,
                k.iter()
                    .map(|k| {
                        (
                            k.title.clone(),
                            k.vault.clone(),
                            k.fingerprint.clone(),
                            k.item_id.clone(),
                        )
                    })
                    .collect::<Vec<_>>(),
                vec![],
            )
        } else {
            self.agent.with(|s| {
                (
                    s.running,
                    s.error.clone(),
                    s.keys
                        .iter()
                        .map(|k| {
                            (
                                k.title.clone(),
                                k.vault.clone(),
                                k.fingerprint.clone(),
                                k.item_id.clone(),
                            )
                        })
                        .collect::<Vec<_>>(),
                    s.activity.clone(),
                )
            })
        };
        let sock = agent::socket_path();
        if self.agent_config_text.is_empty() {
            self.agent_config_text = agent::read_config(d);
        }
        let mut toggle = None;
        let mut copy: Option<(String, &str)> = None;
        let approvals = self.agent.approval_count();
        let mut revoke = false;
        let mut save_cfg = false;
        let mut reset_cfg = false;
        let mut open_item = None;
        let cfg_msg = self.agent_config_msg.clone();
        let cfg_text = &mut self.agent_config_text;
        egui::ScrollArea::vertical().id_salt("agent").content_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 28 }).show(ui, |ui| {
            page_title(
                ui,
                t!("SSH agent", "Agente SSH"),
                t!(
                    "Use the SSH keys saved here with ssh, git and other tools, without keeping them in the clear on disk.",
                    "Usa le chiavi SSH salvate qui con ssh, git e gli altri strumenti, senza tenerle in chiaro su disco."
                ),
            );
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (tone, t) = if !enabled {
                        (Tone::Neutral, t!("Off", "Disattivato"))
                    } else if running {
                        (Tone::Ok, t!("Running", "In esecuzione"))
                    } else {
                        (Tone::Danger, t!("Not started", "Non avviato"))
                    };
                    ui.label(RichText::new(t!("Agent", "Agente")).size(16.0).family(semibold()).color(ink()));
                    pill(ui, tone, t);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut e = enabled;
                        if check_box(ui, &mut e, t!("Use the SSH agent", "Usa l'agente SSH")).changed() {
                            toggle = Some(e);
                        }
                    });
                });
                if let Some(e) = &err {
                    ui.label(RichText::new(e).color(danger()));
                }
                ui.add_space(6.0);
                let config = agent::usage::ssh_config(&sock);
                if let Some(cfg) = &config {
                    ui.label(RichText::new(t!("To use it, add to ~/.ssh/config:", "Per usarlo, aggiungi a ~/.ssh/config:")).color(muted()));
                    code_sheet(ui, cfg);
                } else {
                    // a pipe name is all backslashes, which the quoting of OpenSSH's configuration file may read as escapes
                    ui.label(RichText::new(t!("To use it, point SSH_AUTH_SOCK at the agent's pipe (PowerShell):", "Per usarlo, punta SSH_AUTH_SOCK alla pipe dell'agente (PowerShell):")).color(muted()));
                    code_sheet(ui, &agent::usage::env_command(&sock));
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(cfg) = &config
                        && tonal_button(ui, None, t!("Copy SSH configuration", "Copia configurazione SSH")).clicked()
                    {
                        copy = Some((cfg.clone(), t!("SSH configuration", "Configurazione SSH")));
                    }
                    if tonal_button(ui, None, t!("Copy SSH_AUTH_SOCK", "Copia SSH_AUTH_SOCK")).clicked() {
                        copy = Some((agent::usage::env_command(&sock), t!("Command", "Comando")));
                    }
                    if tonal_button(ui, None, t!("Copy test command", "Copia comando di prova")).clicked() {
                        copy = Some((agent::usage::test_command(&sock), t!("Test command", "Comando di prova")));
                    }
                });
            });
            ui.add_space(16.0);
            card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let title = t!("Keys offered to servers, in order", "Chiavi offerte ai server, in ordine");
                ui.label(RichText::new(title).size(16.0).family(semibold()).color(ink()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if approvals > 0 && tonal_button(ui, None, t!("Revoke all", "Revoca tutte")).clicked() {
                        revoke = true;
                    }
                    let in_force = tf!("Approvals in force now: {approvals}", "Autorizzazioni valide ora: {approvals}");
                    ui.label(RichText::new(in_force).size(13.0).color(muted()));
                });
            });
            ui.add_space(8.0);
            if keys.is_empty() {
                ui.label(
                    RichText::new(tf!(
                        "No SSH key is set up for the agent. Create an SSH key in the vault “{first_vault}” or edit the configuration file below.",
                        "Nessuna chiave SSH è configurata per l'agente. Crea una chiave SSH nell'archivio «{first_vault}» oppure modifica il file di configurazione qui sotto."
                    ))
                        .color(muted()),
                );
            }
            if keys.len() > agent::SIX_KEY_LIMIT {
                card_frame().fill(pal().warn_soft).inner_margin(Margin::same(16)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t!("SSH servers' six-key limit", "Limite di sei chiavi dei server SSH")).family(semibold()).color(ink()));
                    ui.label(
                        RichText::new(tf!(
                            "You have {} keys enabled. Many servers close the connection after 6 attempts (“Too many authentication failures”): put the keys you use most first in the configuration file, or name the right key for each host in ~/.ssh/config.",
                            "Hai {} chiavi abilitate. Molti server rifiutano la connessione dopo 6 tentativi («Too many authentication failures»): metti per prime nel file di configurazione le chiavi che usi di più, oppure indica la chiave giusta per ogni host in ~/.ssh/config.",
                            keys.len()
                        ))
                        .size(12.0)
                        .color(ink()),
                    );
                });
                ui.add_space(6.0);
            }
            for (n, (t, v, fp, id)) in keys.iter().enumerate() {
                let detail = format!("{v} · {}", crate::vault::short_fp(fp));
                if key_row(ui, n + 1, t, &detail) {
                    open_item = Some(id.clone());
                }
            }
            });
            ui.add_space(16.0);
            card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let title = t!("Configuration file (agent.toml)", "File di configurazione (agent.toml)");
            ui.label(RichText::new(title).size(16.0).family(semibold()).color(ink()));
            ui.label(RichText::new(agent::config_path().display().to_string()).size(12.0).color(muted()));
            ui.add_space(8.0);
            // the editor is a sheet on the card: the frame gives it the round corners a bare multi-line field lacks
            egui::Frame::new()
                .fill(pal().raised)
                .stroke(Stroke::new(1.0, pal().line_strong))
                .corner_radius(CornerRadius::same(ROW_RADIUS as u8))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    let editor = egui::TextEdit::multiline(cfg_text).font(egui::TextStyle::Monospace).desired_rows(10);
                    ui.add(editor.frame(egui::Frame::NONE).desired_width(f32::INFINITY));
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary_button(ui, t!("Save configuration", "Salva configurazione")).clicked() {
                    save_cfg = true;
                }
                if tonal_button(ui, None, t!("Restore default", "Ripristina predefinita")).clicked() {
                    reset_cfg = true;
                }
                if let Some((ok, m)) = &cfg_msg {
                    ui.label(RichText::new(m).color(if *ok { good() } else { danger() }));
                }
            });
            });
            ui.add_space(16.0);
            card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t!("SSH activity", "Attività SSH")).size(16.0).family(semibold()).color(ink()));
            ui.add_space(4.0);
            if activity.is_empty() {
                ui.label(RichText::new(t!("Your SSH activity will show up here.", "La tua attività SSH comparirà qui.")).color(muted()));
            }
            for a in activity.iter().take(50) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(fmt_time(a.time)).size(12.0).color(muted()));
                    ui.label(RichText::new(&a.process).family(semibold()).color(ink()));
                    ui.label(RichText::new(tf!("used “{}”", "ha usato «{}»", a.key)).color(ink()));
                    ui.label(RichText::new(a.outcome_text()).color(if a.allowed() { good() } else { danger() }));
                });
                if !a.detail.is_empty() {
                    ui.label(RichText::new(format!("    {}", a.detail)).size(12.0).color(muted()));
                }
            }
            });
        });
        if revoke {
            self.agent.revoke_all();
            self.toast(t!(
                "Approvals revoked: the next request will be asked again",
                "Autorizzazioni revocate: la prossima richiesta verrà chiesta di nuovo"
            ));
        }
        if let Some((t, w)) = copy {
            let ctx = ui.ctx().clone();
            self.copy(&ctx, &t, w);
        }
        if let Some(e) = toggle {
            if let Some(s) = self.session.as_mut() {
                s.data.settings.ssh_agent_enabled = e;
            }
            self.save();
        }
        if reset_cfg && let Some(d) = self.data() {
            self.agent_config_text = agent::default_config(d);
        }
        if save_cfg && !shot {
            match agent::validate_config(&self.agent_config_text) {
                Ok(n) => {
                    let r = std::fs::create_dir_all(data_dir())
                        .and_then(|_| std::fs::write(agent::config_path(), &self.agent_config_text));
                    self.agent_config_msg = Some(match r {
                        Ok(_) => (
                            true,
                            if n == 1 {
                                t!("Saved (1 rule)", "Salvata (1 regola)").into()
                            } else {
                                tf!("Saved ({n} rules)", "Salvata ({n} regole)")
                            },
                        ),
                        Err(e) => (false, e.to_string()),
                    });
                    self.sync_agent();
                }
                Err(e) => {
                    self.agent_config_msg =
                        Some((false, tf!("Error: {}", "Errore: {}", e.lines().next().unwrap_or(""))))
                }
            }
        }
        if let Some(id) = open_item {
            self.nav = Nav::All;
            self.selected = Some(id);
        }
    }
}
