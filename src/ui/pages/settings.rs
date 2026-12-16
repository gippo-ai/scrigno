//! Settings page: security, SSH, vaults, account, import and export.

use super::{page_title, settings_card};
use crate::ui::App;
use crate::ui::appearance::{self, Appearance};
use crate::ui::icons::Icon;
use crate::ui::secret::SecretUi;
use crate::ui::theme::{danger, good, ink, muted};
use crate::ui::widgets::segmented;
use crate::ui::widgets::tonal_button;
use crate::ui::widgets::{check_box, shortcut};
use crate::ui::widgets::{combo_box, language_combo};
use crate::vault::{ApprovalDuration, AuthModel, CLIPBOARD_CLEAR_SECS, KeyGenType, csv, data_dir, write_private};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let backup_files = self.backup_files();
        let Some(s) = self.session.as_ref() else { return };
        let mut settings = s.data.settings.clone();
        let before = settings.clone();
        let secret = s.secret_key.clone();
        let vaults = s.data.vaults.clone();
        let counts: Vec<usize> = vaults
            .iter()
            .map(|v| s.data.items.iter().filter(|i| i.vault == v.id).count())
            .collect();
        let cli_recent: Vec<_> = s.data.cli_activity.iter().rev().take(8).cloned().collect();
        let cli_error = self.cli.error();
        let recovery_info = s.data.recovery.clone();
        let mut recovery_choice = super::recovery_settings::Choice::None;
        let mut backup_choice = super::backup_settings::Choice::None;
        let backup_msg = self.backup_msg.clone();
        let confirm_delete = self.backup_confirm_delete;
        let mut change_pw = false;
        let mut export_csv = false;
        let mut import_csv = false;
        // (vault id, new name, whether typing is over and the name is to be saved)
        let mut rename: Option<(String, String, bool)> = None;
        let mut delete_vault: Option<String> = None;
        let mut toggle_sk = false;
        let mut forget_device = false;
        let device_loc = self.device_loc;
        let show_sk = self.show_secret_key;
        let mut appearance = self.appearance;
        let mut language = crate::i18n::lang();
        let cp_msg = self.cp_msg.clone();
        let csv_msg = self.csv_msg.clone();
        let (cp_current, cp_new, cp_new2, csv_path) = (
            &mut self.cp_current, &mut self.cp_new, &mut self.cp_new2, &mut self.csv_path,
        );
        egui::ScrollArea::vertical().id_salt("settings").content_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 28 }).show(ui, |ui| {
            page_title(ui, t!("Settings", "Impostazioni"), t!("Security, SSH agent, account and data.", "Sicurezza, agente SSH, account e dati."));
            let st = &mut settings;
            settings_card(ui, t!("Appearance", "Aspetto"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("Theme", "Tema"));
                    segmented(
                        ui,
                        &mut appearance,
                        &[
                            (Appearance::System, Icon::Monitor, t!("Match system", "Come il sistema")),
                            (Appearance::Light, Icon::Sun, t!("Light", "Chiaro")),
                            (Appearance::Dark, Icon::Moon, t!("Dark", "Scuro")),
                        ],
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Language / Lingua");
                    language_combo(ui, &mut language);
                });
            });
            settings_card(ui, t!("Security", "Sicurezza"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("Lock automatically after", "Blocca automaticamente dopo"));
                    let label = |m: i64| match m {
                        m if m < 0 => t!("Never", "Mai").to_string(),
                        0 => t!("Immediately", "Subito").to_string(),
                        1 => t!("1 minute", "1 minuto").to_string(),
                        m => tf!("{m} minutes", "{m} minuti"),
                    };
                    combo_box("al").selected_text(label(st.autolock_minutes)).show_ui(ui, |ui| {
                        for m in [0, 1, 2, 5, 10, 15, 30, 60, 240, 480, -1] {
                            ui.selectable_value(&mut st.autolock_minutes, m, label(m));
                        }
                    });
                    ui.label(t!("of inactivity", "di inattività"));
                });
                check_box(ui, &mut st.clear_clipboard, tf!("Clear copied items from the clipboard after {CLIPBOARD_CLEAR_SECS} seconds", "Rimuovi gli elementi copiati dagli appunti dopo {CLIPBOARD_CLEAR_SECS} secondi"));
                check_box(ui, &mut st.lock_on_sleep, t!("Lock when the computer wakes from sleep", "Blocca quando il computer esce dallo stop"));
                check_box(ui, &mut st.reveal_passwords, t!("Always show passwords and hidden fields", "Mostra sempre password e campi nascosti"));
                let keys = shortcut(t!("⌘⇧L lock · ⌘F search · ⌘N new item · ⌘, settings · ↑ ↓ move through the list", "⌘⇧L blocca · ⌘F cerca · ⌘N nuovo elemento · ⌘, impostazioni · ↑ ↓ scorrono l'elenco"));
                ui.label(RichText::new(tf!("Shortcuts: {keys}", "Scorciatoie: {keys}")).size(12.0).color(muted()));
            });
            settings_card(ui, t!("SSH agent and keys", "Agente SSH e chiavi"), |ui| {
                check_box(ui, &mut st.ssh_agent_enabled, t!("Use the SSH agent", "Usa l'agente SSH"));
                ui.horizontal(|ui| {
                    ui.label(t!("Remember approvals", "Ricorda le autorizzazioni"));
                    combo_box("ad").selected_text(st.approval_duration.label()).show_ui(ui, |ui| {
                        for d in ApprovalDuration::ALL {
                            ui.selectable_value(&mut st.approval_duration, d, d.label());
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(t!("Ask for approval for", "Chiedi l'autorizzazione per"));
                    combo_box("am").selected_text(st.approval_model.label()).show_ui(ui, |ui| {
                        for m in [AuthModel::ApplicationAndTerminalSession, AuthModel::Application] {
                            ui.selectable_value(&mut st.approval_model, m, m.label());
                        }
                    });
                });
                check_box(ui, &mut st.allow_sha1_rsa, t!("Allow RSA signatures with SHA-1 (ssh-rsa) for very old servers", "Consenti firme RSA con SHA-1 (ssh-rsa) per server molto vecchi"));
                ui.label(RichText::new(t!("Off by default: SHA-1 is no longer considered safe, and recent OpenSSH clients use rsa-sha2.", "Disattivato per impostazione predefinita: SHA-1 non è più considerato sicuro e i client OpenSSH recenti usano rsa-sha2.")).size(12.0).color(muted()));
                ui.horizontal(|ui| {
                    ui.label(t!("Default type for new keys", "Tipo predefinito per le nuove chiavi"));
                    segmented(
                        ui,
                        &mut st.keygen_type,
                        &[(KeyGenType::Ed25519, Icon::Key, "Ed25519"), (KeyGenType::Rsa, Icon::Key, "RSA")],
                    );
                    combo_box("rb").selected_text(format!("{} bit", st.rsa_bits)).show_ui(ui, |ui| {
                        for b in crate::ssh::keys::RSA_SIZES {
                            ui.selectable_value(&mut st.rsa_bits, b, format!("{b} bit"));
                        }
                    });
                });
            });
            recovery_choice = super::recovery_settings::recovery_card(ui, recovery_info.as_ref());
            let msg = backup_msg.as_ref();
            backup_choice = super::backup_settings::backup_card(ui, st, msg, &backup_files, confirm_delete);
            super::cli_settings::cli_card(ui, st, &cli_recent, cli_error.as_deref());
            settings_card(ui, t!("Vaults", "Archivi"), |ui| {
                for (n, v) in vaults.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut name = v.name.clone();
                        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(200.0));
                        // the name changes as it is typed, and is saved once, when the field is left
                        let dirty = r.id.with("dirty");
                        if r.changed() {
                            ui.data_mut(|d| d.insert_temp(dirty, true));
                            rename = Some((v.id.clone(), name, false));
                        } else if r.lost_focus() && ui.data_mut(|d| d.remove_temp::<bool>(dirty)).unwrap_or(false) {
                            rename = Some((v.id.clone(), name, true));
                        }
                        let count = if counts[n] == 1 {
                            t!("1 item", "1 elemento").to_string()
                        } else {
                            tf!("{} items", "{} elementi", counts[n])
                        };
                        ui.label(RichText::new(count).color(muted()));
                        if vaults.len() > 1 && counts[n] == 0 && tonal_button(ui, None, t!("Delete vault", "Elimina archivio")).clicked() {
                            delete_vault = Some(v.id.clone());
                        }
                    });
                }
                ui.label(RichText::new(t!("A vault can be deleted only when it is empty. Its name matters to the SSH agent's configuration file.", "Un archivio si può eliminare solo quando è vuoto. Il nome conta per il file di configurazione dell'agente SSH.")).size(12.0).color(muted()));
            });
            settings_card(ui, "Account", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Secret Key:");
                    ui.label(RichText::new(if show_sk { secret.to_string() } else { "A3-••••••-••••••-•••••-•••••-•••••-•••••".into() }).monospace().color(ink()));
                    if tonal_button(ui, None, if show_sk { t!("Hide", "Nascondi") } else { t!("Show", "Mostra") }).clicked() {
                        toggle_sk = true;
                    }
                });
                ui.horizontal(|ui| {
                    let (text, color) = match device_loc {
                        Some(l) => (tf!("Remembered on this device: {}", "Ricordata su questo dispositivo: {}", l.label()), muted()),
                        None => (t!("Not remembered on this device: it is asked at every unlock", "Non ricordata su questo dispositivo: va inserita a ogni sblocco").to_string(), good()),
                    };
                    ui.label(RichText::new(text).size(12.0).color(color));
                    if device_loc.is_some() && tonal_button(ui, None, t!("Forget", "Dimentica")).clicked() {
                        forget_device = true;
                    }
                });
                ui.add_space(6.0);
                ui.label(RichText::new(t!("Change master password", "Cambia password principale")).family(crate::ui::theme::semibold()).color(ink()));
                ui.horizontal(|ui| {
                    ui.secret_edit(egui::TextEdit::singleline(cp_current).password(true).hint_text(t!("current", "attuale")).desired_width(150.0));
                    ui.secret_edit(egui::TextEdit::singleline(cp_new).password(true).hint_text(t!("new", "nuova")).desired_width(150.0));
                    ui.secret_edit(egui::TextEdit::singleline(cp_new2).password(true).hint_text(t!("confirm", "conferma")).desired_width(150.0));
                    if tonal_button(ui, None, t!("Change", "Cambia")).clicked() {
                        change_pw = true;
                    }
                });
                if let Some((ok, m)) = &cp_msg {
                    ui.label(RichText::new(m).color(if *ok { good() } else { danger() }));
                }
            });
            settings_card(ui, t!("Import and export", "Importa ed esporta"), |ui| {
                ui.label(RichText::new(t!("CSV file with columns: title, url, username, password, notes, otp", "File CSV con colonne: title, url, username, password, notes, otp")).size(12.0).color(muted()));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(csv_path).hint_text(t!("path of the .csv file to import", "percorso del file .csv da importare")).desired_width(320.0));
                    if tonal_button(ui, None, t!("Import logins", "Importa login")).clicked() {
                        import_csv = true;
                    }
                });
                if ui.button(t!("Export logins as CSV (not encrypted) to Downloads", "Esporta i login in CSV (non cifrato) nei Download")).clicked() {
                    export_csv = true;
                }
                if let Some((ok, m)) = &csv_msg {
                    ui.label(RichText::new(m).color(if *ok { good() } else { danger() }));
                }
                ui.label(RichText::new(tf!("Encrypted vault: {}", "Archivio cifrato: {}", data_dir().join("vault.scrigno").display())).size(12.0).color(muted()));
            });
            // the notice GPL section 5(d) asks an interactive program to show
            settings_card(ui, t!("About", "Informazioni"), |ui| {
                ui.label(format!("Scrigno {}", env!("CARGO_PKG_VERSION")));
                let notice = t!(
                    "Free software under the GNU General Public License, version 3 or later, with no warranty.",
                    "Software libero con licenza GNU General Public License, versione 3 o successiva, senza garanzia."
                );
                ui.label(RichText::new(notice).size(12.0).color(muted()));
                let source = tf!("Source code: {}", "Codice sorgente: {}", env!("CARGO_PKG_REPOSITORY"));
                ui.label(RichText::new(source).size(12.0).color(muted()));
            });
        });
        if toggle_sk {
            self.show_secret_key = !self.show_secret_key;
        }
        match backup_choice {
            super::backup_settings::Choice::BackupNow => {
                self.backup_confirm_delete = false;
                self.run_backup();
            }
            super::backup_settings::Choice::DeleteAll if self.backup_confirm_delete => {
                self.backup_confirm_delete = false;
                self.delete_backups();
            }
            super::backup_settings::Choice::DeleteAll => self.backup_confirm_delete = true,
            super::backup_settings::Choice::None => {}
        }
        match recovery_choice {
            super::recovery_settings::Choice::MakeShares => self.open_make_shares(),
            super::recovery_settings::Choice::Rotate => self.open_rotate(),
            super::recovery_settings::Choice::None => {}
        }
        if forget_device {
            self.forget_device();
        }
        if appearance != self.appearance {
            self.appearance = appearance;
            ui.ctx().set_theme(appearance.preference());
            appearance::save(appearance);
        }
        if language != crate::i18n::lang() {
            appearance::set_language(language);
        }
        let mut dirty = settings != before;
        if dirty {
            self.approve_duration = settings.approval_duration;
            self.agent.set_policy(settings.approval_model, settings.allow_sha1_rsa);
        }
        let Some(s) = self.session.as_mut() else { return };
        s.data.settings = settings;
        if let Some((id, name, done)) = rename {
            if let Some(v) = s.data.vaults.iter_mut().find(|v| v.id == id) {
                // an emptied name is not kept: the vault goes back to a name it can be found by
                v.name = if done && name.trim().is_empty() {
                    t!("Vault", "Archivio").into()
                } else {
                    name
                };
            }
            dirty |= done;
        }
        if let Some(id) = delete_vault {
            s.data.vaults.retain(|v| v.id != id);
            dirty = true;
        }
        if change_pw {
            self.cp_msg = Some(if let Err(e) = crate::vault::password::check(&self.cp_new) {
                (false, e)
            } else if self.cp_new != self.cp_new2 {
                (
                    false,
                    t!("The passwords do not match", "Le password non coincidono").into(),
                )
            } else if !s.persist || !s.verify_password(&self.cp_current) {
                (
                    false,
                    t!(
                        "The current password is not correct",
                        "La password attuale non è corretta"
                    )
                    .into(),
                )
            } else {
                match s.change_password(&self.cp_new) {
                    Ok(_) => {
                        self.cp_current.clear();
                        self.cp_new.clear();
                        self.cp_new2.clear();
                        let note = if !s.data.settings.backup_dir.trim().is_empty() {
                            t!(
                                ". Existing backups still open with the old password: delete them if you no longer want them",
                                ". I backup già fatti restano apribili con la vecchia password: eliminali se non li vuoi più"
                            )
                        } else {
                            ""
                        };
                        (
                            true,
                            tf!("Master password changed{note}", "Password principale cambiata{note}"),
                        )
                    }
                    Err(e) => (false, e.to_string()),
                }
            });
        }
        if export_csv {
            let path = dirs::download_dir()
                .unwrap_or_else(data_dir)
                .join(t!("Scrigno - export.csv", "Scrigno - esportazione.csv"));
            let out = csv::export_logins(&s.data.items);
            self.csv_msg = Some(match write_private(&path, &out) {
                Ok(_) => (true, tf!("Exported to {}", "Esportato in {}", path.display())),
                Err(e) => (false, e.to_string()),
            });
        }
        if import_csv {
            let vault = s.data.vaults[0].id.clone();
            self.csv_msg = Some(match std::fs::read_to_string(self.csv_path.trim()) {
                Ok(text) => {
                    let items = csv::items_from_csv(&text, &vault);
                    let n = items.len();
                    s.data.items.extend(items);
                    dirty = true;
                    (
                        n > 0,
                        if n == 1 {
                            t!("1 login imported", "1 login importato").into()
                        } else {
                            tf!("{n} logins imported", "{n} login importati")
                        },
                    )
                }
                Err(e) => (false, e.to_string()),
            });
        }
        if dirty {
            self.save();
        }
    }
}
