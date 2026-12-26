//! Settings page: security, SSH, vaults, account, import and export.

use super::{page_title, setting_row, settings_card};
use crate::ui::App;
use crate::ui::appearance::{self, Appearance};
use crate::ui::icons::Icon;
use crate::ui::secret::SecretUi;
use crate::ui::state::SettingsTab;
use crate::ui::theme::{danger, good, ink, muted};
use crate::ui::widgets::segmented;
use crate::ui::widgets::tonal_button;
use crate::ui::widgets::{check_box, shortcut};
use crate::ui::widgets::{combo_box, language_combo};
use crate::vault::{
    ApprovalDuration, AuthModel, CAPTURE_PROTECTION, CLIPBOARD_CLEAR_SECS, KeyGenType, csv, data_dir, write_private,
};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn clear_account_form(&mut self) {
        self.show_secret_key = false;
        self.confirm_forget = false;
        self.cp_current.clear();
        self.cp_new.clear();
        self.cp_new2.clear();
        self.cp_msg = None;
        self.backup_confirm_delete = false;
    }

    pub(in crate::ui) fn settings_page(&mut self, ui: &mut egui::Ui) {
        use SettingsTab::*;
        page_title(
            ui,
            t!("Settings", "Impostazioni"),
            t!(
                "Manage this device and your local vault.",
                "Gestisci il dispositivo e il tuo archivio locale."
            ),
        );
        if segmented(
            ui,
            &mut self.settings_tab,
            &[
                (Protection, Icon::Lock, t!("Security", "Sicurezza")),
                (Recovery, Icon::Refresh, t!("Recovery", "Recupero")),
                (Data, Icon::Layers, t!("Data", "Dati")),
                (Browser, Icon::Globe, "Browser"),
                (Developer, Icon::Terminal, "SSH / CLI"),
                (General, Icon::Monitor, t!("General", "Generali")),
            ],
        ) {
            self.clear_account_form();
        }
        ui.add_space(16.0);
        let tab = self.settings_tab;
        let backup_files = if tab == Recovery {
            self.backup_files()
        } else {
            Vec::new()
        };
        let Some(s) = self.session.as_ref() else { return };
        let mut settings = s.data.settings.clone();
        let before = settings.clone();
        let secret = &s.secret_key;
        let kdf = s.kdf_params();
        let memory = if kdf.memory_kib.is_multiple_of(1024) {
            format!("{} MiB", kdf.memory_kib / 1024)
        } else {
            format!("{} KiB", kdf.memory_kib)
        };
        let passes = kdf.iterations;
        let lanes = kdf.lanes;
        let derivation = tf!(
            "Argon2id · {memory} · {passes} passes · {lanes} lanes",
            "Argon2id · {memory} · {passes} passaggi · {lanes} corsie"
        );
        let vaults = s.data.vaults.clone();
        let counts: Vec<usize> = vaults
            .iter()
            .map(|v| s.data.items.iter().filter(|i| i.vault == v.id).count())
            .collect();
        let cli_recent: Vec<_> = s.data.cli_activity.iter().rev().take(8).cloned().collect();
        let cli_error = self.cli.error();
        let recovery_info = s.data.recovery.clone();
        let browser_view = super::browser_settings::View::of(&mut self.browser, &s.data, tab == Browser);
        let mut browser_choice = super::browser_settings::Choice::default();
        let mut recovery_choice = super::recovery_settings::Choice::None;
        let mut backup_choice = super::backup_settings::Choice::None;
        let mut update_choice = super::update_settings::Choice::None;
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
        egui::ScrollArea::vertical().id_salt(("settings",tab)).content_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 28 }).show(ui, |ui| {
            let st = &mut settings;
            match tab {
                Protection => {
                    settings_card(ui, t!("Security", "Sicurezza"), |ui| {
                        setting_row(ui, t!("Lock automatically after", "Blocca automaticamente dopo"), |ui| {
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
                        check_box(ui, &mut st.lock_with_screen, t!("Lock when the screen is locked", "Blocca quando si blocca lo schermo"));
                        if CAPTURE_PROTECTION {
                            check_box(ui, &mut st.hide_from_capture, t!("Keep the window out of screenshots and screen sharing", "Escludi la finestra da screenshot e condivisione dello schermo"));
                        }
                        check_box(ui, &mut st.reveal_passwords, t!("Always show passwords and hidden fields", "Mostra sempre password e campi nascosti"));
                        let keys = shortcut(t!("⌘⇧L lock · ⌘F search · ⌘N new item · ⌘, settings · ↑ ↓ move through the list", "⌘⇧L blocca · ⌘F cerca · ⌘N nuovo elemento · ⌘, impostazioni · ↑ ↓ scorrono l'elenco"));
                        ui.label(RichText::new(tf!("Shortcuts: {keys}", "Scorciatoie: {keys}")).size(12.0).color(muted()));
                    });
                    settings_card(ui, "Account", |ui| {
                        setting_row(ui, t!("Local encryption","Cifratura locale"), |ui| {
                            ui.label(RichText::new("AES-256-GCM").family(crate::ui::theme::semibold()).color(ink()));
                            ui.label(RichText::new(&derivation).color(muted()));
                        });
                        setting_row(ui, "Secret Key", |ui| {
                            ui.label(RichText::new(if show_sk { secret.as_str() } else { "A3-••••••-••••••-•••••-•••••-•••••-•••••" }).monospace().color(ink()));
                            if tonal_button(ui, None, if show_sk { t!("Hide", "Nascondi") } else { t!("Show", "Mostra") }).clicked() {
                                toggle_sk = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            let (text, color) = match device_loc {
                                Some(crate::vault::Location::File) => (t!("Legacy file in plaintext beside your vault", "Vecchio file in chiaro accanto all'archivio").to_string(), danger()),
                                Some(l) => (tf!("Remembered on this device: {}", "Ricordata su questo dispositivo: {}", l.label()), muted()),
                                None => (t!("Not remembered on this device: it is asked at every unlock", "Non ricordata su questo dispositivo: va inserita a ogni sblocco").to_string(), good()),
                            };
                            ui.label(RichText::new(text).size(12.0).color(color));
                            if device_loc.is_some() && tonal_button(ui, None, t!("Forget", "Dimentica")).clicked() {
                                self.confirm_forget = true;
                            }
                        });
                        if self.confirm_forget {
                            ui.label(RichText::new(t!("Check your Emergency Kit first. You will need this key at the next unlock.", "Controlla il Kit di emergenza. Al prossimo sblocco dovrai inserire questa chiave.")).color(danger()));
                            ui.horizontal(|ui| {
                                if tonal_button(ui,None,t!("I have a copy, forget key", "Ho una copia, dimentica la chiave")).clicked() {
                                    forget_device = true;
                                    self.confirm_forget = false;
                                }
                                if ui.button(t!("Cancel","Annulla")).clicked() { self.confirm_forget = false; }
                            });
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new(t!("Change master password", "Cambia password principale")).family(crate::ui::theme::semibold()).color(ink()));
                        let min = crate::vault::password::MIN_CHARS;
                        ui.label(RichText::new(tf!("Choose a unique passphrase of at least {min} characters.", "Scegli una frase unica di almeno {min} caratteri.")).size(12.0).color(muted()));
                        ui.horizontal_wrapped(|ui| {
                            for (label,field) in [
                                (t!("Current password","Password attuale"),cp_current),
                                (t!("New password","Nuova password"),cp_new),
                                (t!("Confirm password","Conferma password"),cp_new2),
                            ] {
                                ui.vertical(|ui| {
                                    ui.set_width(158.0);
                                    let name=ui.label(RichText::new(label).size(13.0).color(muted()));
                                    ui.secret_edit(egui::TextEdit::singleline(field).password(true).desired_width(f32::INFINITY)).labelled_by(name.id);
                                });
                            }
                            if tonal_button(ui, None, t!("Change", "Cambia")).clicked() {
                                change_pw = true;
                            }
                        });
                        if let Some((ok, m)) = &cp_msg {
                            ui.label(RichText::new(m).color(if *ok { good() } else { danger() }));
                        }
                    });
                }
                Recovery => {
                    recovery_choice = super::recovery_settings::recovery_card(ui, recovery_info.as_ref());
                    let msg = backup_msg.as_ref();
                    backup_choice = super::backup_settings::backup_card(ui, st, msg, &backup_files, confirm_delete);
                }
                Data => {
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
                }
                Browser => browser_choice = super::browser_settings::browser_card(ui, st, &browser_view),
                Developer => {
                    settings_card(ui, t!("SSH agent and keys", "Agente SSH e chiavi"), |ui| {
                        check_box(ui, &mut st.ssh_agent_enabled, t!("Use the SSH agent", "Usa l'agente SSH"));
                        setting_row(ui, t!("Remember approvals", "Ricorda le autorizzazioni"), |ui| {
                            combo_box("ad").selected_text(st.approval_duration.label()).show_ui(ui, |ui| {
                                for d in ApprovalDuration::ALL {
                                    ui.selectable_value(&mut st.approval_duration, d, d.label());
                                }
                            });
                        });
                        setting_row(ui, t!("Ask for approval for", "Chiedi l'autorizzazione per"), |ui| {
                            combo_box("am").selected_text(st.approval_model.label()).show_ui(ui, |ui| {
                                for m in [AuthModel::ApplicationAndTerminalSession, AuthModel::Application] {
                                    ui.selectable_value(&mut st.approval_model, m, m.label());
                                }
                            });
                        });
                        check_box(ui, &mut st.allow_sha1_rsa, t!("Allow RSA signatures with SHA-1 (ssh-rsa) for very old servers", "Consenti firme RSA con SHA-1 (ssh-rsa) per server molto vecchi"));
                        ui.label(RichText::new(t!("Off by default: SHA-1 is no longer considered safe, and recent OpenSSH clients use rsa-sha2.", "Disattivato per impostazione predefinita: SHA-1 non è più considerato sicuro e i client OpenSSH recenti usano rsa-sha2.")).size(12.0).color(muted()));
                        setting_row(ui, t!("Default type for new keys", "Tipo predefinito per le nuove chiavi"), |ui| {
                            combo_box("kt").selected_text(st.keygen_type.label()).show_ui(ui, |ui| {
                                for kind in KeyGenType::ALL {
                                    ui.selectable_value(&mut st.keygen_type, kind, kind.label());
                                }
                            });
                            if st.keygen_type == KeyGenType::Rsa {
                                combo_box("rb").selected_text(format!("{} bit", st.rsa_bits)).show_ui(ui, |ui| {
                                    for b in crate::ssh::keys::RSA_SIZES {
                                        ui.selectable_value(&mut st.rsa_bits, b, format!("{b} bit"));
                                    }
                                });
                            }
                        });
                    });
                    super::cli_settings::cli_card(ui, st, &cli_recent, cli_error.as_deref());
                }
                General => {
                    settings_card(ui, t!("Appearance", "Aspetto"), |ui| {
                        setting_row(ui, t!("Theme", "Tema"), |ui| {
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
                        setting_row(ui, "Language / Lingua", |ui| {
                            language_combo(ui, &mut language);
                        });
                    });
                    update_choice = super::update_settings::update_card(ui, &mut self.updates);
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
                }
            }
        });
        if toggle_sk {
            self.show_secret_key = !self.show_secret_key;
        }
        match update_choice {
            super::update_settings::Choice::CheckNow => self.updates.check(ui.ctx(), true),
            super::update_settings::Choice::Show => self.updates.window = true,
            super::update_settings::Choice::Restart => match self.updates.relaunch() {
                Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.toast(e),
            },
            super::update_settings::Choice::Auto => self.updates.save(),
            super::update_settings::Choice::None => {}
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
        self.browser_choice(ui.ctx(), &browser_choice, &browser_view);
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
            self.csv_msg = Some(match crate::ui::screens::export_dir() {
                Ok(dir) => {
                    let path = dir.join(t!("Scrigno - export.csv", "Scrigno - esportazione.csv"));
                    let out = zeroize::Zeroizing::new(csv::export_logins(&s.data.items));
                    match write_private(&path, &out) {
                        Ok(_) => (true, tf!("Exported to {}", "Esportato in {}", path.display())),
                        Err(e) => (false, e.to_string()),
                    }
                }
                Err(e) => (false, e),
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
