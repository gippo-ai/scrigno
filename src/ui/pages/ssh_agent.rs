//! SSH agent page: status, offered keys, agent.toml editor, activity.

use super::page_title;
use crate::ssh::agent;
use crate::time::fmt_time;
use crate::ui::App;
use crate::ui::state::Nav;
use crate::ui::theme::{danger, good, ink, muted, warn};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{card_frame, item_icon, primary_button, tonal_button};
use crate::vault::{Category, data_dir};
use eframe::egui::{self, Align, Layout, Margin, RichText};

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
            card_frame().inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (c, t) = if !enabled {
                        (muted(), t!("Off", "Disattivato"))
                    } else if running {
                        (good(), t!("Running", "In esecuzione"))
                    } else {
                        (danger(), t!("Not started", "Non avviato"))
                    };
                    ui.label(RichText::new("●").color(c));
                    ui.label(RichText::new(t).family(crate::ui::theme::semibold()).color(ink()));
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
                    ui.add(egui::Label::new(RichText::new(cfg).monospace().size(12.0).color(ink())).wrap());
                } else {
                    // a pipe name is all backslashes, which the quoting of OpenSSH's configuration file may read as escapes
                    ui.label(RichText::new(t!("To use it, point SSH_AUTH_SOCK at the agent's pipe (PowerShell):", "Per usarlo, punta SSH_AUTH_SOCK alla pipe dell'agente (PowerShell):")).color(muted()));
                    ui.add(egui::Label::new(RichText::new(agent::usage::env_command(&sock)).monospace().size(12.0).color(ink())).wrap());
                }
                ui.horizontal(|ui| {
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
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tf!("Approvals in force now: {approvals}", "Autorizzazioni valide ora: {approvals}")).color(muted()));
                if approvals > 0 && tonal_button(ui, None, t!("Revoke all", "Revoca tutte")).clicked() {
                    revoke = true;
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new(t!("Keys offered to servers, in order", "Chiavi offerte ai server, in ordine")).size(16.0).family(crate::ui::theme::semibold()).color(ink()));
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
                card_frame().fill(warn().linear_multiply(0.2)).inner_margin(Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t!("SSH servers' six-key limit", "Limite di sei chiavi dei server SSH")).family(crate::ui::theme::semibold()).color(ink()));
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
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}.", n + 1)).color(muted()));
                    item_icon(ui, Category::SshKey, t, 22.0);
                    if ui.link(RichText::new(t).color(ink())).clicked() {
                        open_item = Some(id.clone());
                    }
                    ui.label(RichText::new(format!("{v} · {}", crate::vault::short_fp(fp))).size(12.0).color(muted()));
                });
            }
            ui.add_space(12.0);
            ui.label(RichText::new(t!("Configuration file (agent.toml)", "File di configurazione (agent.toml)")).size(16.0).family(crate::ui::theme::semibold()).color(ink()));
            ui.label(RichText::new(agent::config_path().display().to_string()).size(12.0).color(muted()));
            let editor = egui::TextEdit::multiline(cfg_text).font(egui::TextStyle::Monospace).desired_rows(10);
            ui.add(editor.desired_width(f32::INFINITY));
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
            ui.add_space(12.0);
            ui.label(RichText::new(t!("SSH activity", "Attività SSH")).size(16.0).family(crate::ui::theme::semibold()).color(ink()));
            if activity.is_empty() {
                ui.label(RichText::new(t!("Your SSH activity will show up here.", "La tua attività SSH comparirà qui.")).color(muted()));
            }
            for a in activity.iter().take(50) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(fmt_time(a.time)).size(12.0).color(muted()));
                    ui.label(RichText::new(&a.process).family(crate::ui::theme::semibold()).color(ink()));
                    ui.label(RichText::new(tf!("used “{}”", "ha usato «{}»", a.key)).color(ink()));
                    ui.label(RichText::new(a.outcome_text()).color(if a.allowed() { good() } else { danger() }));
                });
                if !a.detail.is_empty() {
                    ui.label(RichText::new(format!("    {}", a.detail)).size(12.0).color(muted()));
                }
            }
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
