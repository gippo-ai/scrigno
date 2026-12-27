//! The servers an SSH key is for: any, or only the ones in this list.

use crate::ssh::agent::servers_named;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::theme::{danger, ink, muted, warn};
use crate::ui::widgets::{group_frame, icon_button, tonal_button};
use crate::vault::{Item, SshServer, short_fp};
use eframe::egui::{self, Margin, RichText};

/// What is typed in the field, and what was wrong with it. Kept by the window for as long as it runs: neither is a secret.
#[derive(Clone, Default)]
struct Typed {
    text: String,
    error: Option<String>,
}

enum Change {
    Add(Vec<SshServer>),
    Remove(String),
}

impl App {
    pub(super) fn key_servers_row(&mut self, ui: &mut egui::Ui, item: &Item) {
        let Some(ssh) = &item.ssh else { return };
        // said before the first limit, which changes who can open the vault
        let first = self.data().is_some_and(|d| !d.has_key_limits());
        let at = egui::Id::unique(("key-servers", &item.id));
        let mut typed: Typed = ui.data(|d| d.get_temp(at)).unwrap_or_default();
        let mut change = None;
        ui.add_space(8.0);
        group_frame().inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let small = |text: &str| RichText::new(text).size(12.0).color(muted());
            if ssh.servers.is_empty() {
                ui.label(RichText::new(t!("Works on any server", "Funziona su qualsiasi server")).color(ink()));
            } else {
                ui.label(RichText::new(t!("Works only on these servers", "Funziona solo su questi server")).color(ink()));
            }
            for server in &ssh.servers {
                ui.horizontal(|ui| {
                    if icon_button(ui, Icon::Trash, t!("Remove the server", "Togli il server")).clicked() {
                        change = Some(Change::Remove(server.fingerprint.clone()));
                    }
                    if !server.name.is_empty() {
                        ui.label(RichText::new(&server.name).color(ink()));
                    }
                    let print = RichText::new(short_fp(&server.fingerprint)).monospace().size(12.0);
                    ui.label(print.color(muted())).on_hover_text(&server.fingerprint);
                });
            }
            ui.horizontal_wrapped(|ui| {
                let hint = t!("server name, or SHA256:…", "nome del server, o SHA256:…");
                let edit = ui.add(egui::TextEdit::singleline(&mut typed.text).hint_text(hint).desired_width(260.0));
                if edit.changed() {
                    typed.error = None;
                }
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = !typed.text.trim().is_empty();
                let label = if ssh.servers.is_empty() {
                    t!("Limit to this server", "Limita a questo server")
                } else {
                    t!("Add the server", "Aggiungi il server")
                };
                let add = ui.add_enabled_ui(ready, |ui| tonal_button(ui, None, label));
                if ready && (enter || add.inner.clicked()) {
                    match servers_named(&typed.text) {
                        Ok(found) => {
                            change = Some(Change::Add(found));
                            typed = Typed::default();
                        }
                        Err(e) => typed.error = Some(e),
                    }
                }
            });
            if let Some(e) = &typed.error {
                ui.label(RichText::new(e).size(12.0).color(danger()));
            }
            ui.label(small(t!(
                "With a server in the list the key signs in there and nowhere else. Other requests, Git signatures included, \
                 are refused without asking.",
                "Con un server nell'elenco la chiave fa accedere lì e in nessun altro posto. Le altre richieste, comprese le \
                 firme di Git, vengono rifiutate senza chiedere."
            )));
            if first && !typed.text.trim().is_empty() {
                let text = t!(
                    "Versions of Scrigno without this limit will no longer open the vault: first update every computer that \
                     shares it.",
                    "Le versioni di Scrigno senza questo limite non apriranno più l'archivio: prima aggiorna tutti i computer \
                     che lo condividono."
                );
                ui.label(RichText::new(text).size(12.0).color(warn()));
            }
        });
        ui.data_mut(|d| d.insert_temp(at, typed));
        let Some(change) = change else { return };
        if let Some(i) = self.item_mut(&item.id) {
            i.updated = crate::time::now();
            if let Some(ssh) = i.ssh.as_mut() {
                apply(&mut ssh.servers, change);
            }
        }
        self.save();
    }
}

fn apply(servers: &mut Vec<SshServer>, change: Change) {
    match change {
        Change::Remove(fingerprint) => servers.retain(|s| s.fingerprint != fingerprint),
        Change::Add(found) => {
            for new in found {
                if servers.iter().all(|s| s.fingerprint != new.fingerprint) {
                    servers.push(new);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_listed_once_and_can_be_taken_off() {
        let server = |name: &str, print: &str| SshServer {
            name: name.into(),
            fingerprint: print.into(),
        };
        let mut list = vec![];
        apply(&mut list, Change::Add(vec![server("a", "1"), server("a", "2")]));
        apply(&mut list, Change::Add(vec![server("b", "2"), server("b", "3")]));
        let shown: Vec<_> = list.iter().map(|s| (s.name.as_str(), s.fingerprint.as_str())).collect();
        assert_eq!(shown, [("a", "1"), ("a", "2"), ("b", "3")]);
        apply(&mut list, Change::Remove("2".into()));
        assert_eq!(list.len(), 2);
    }
}
