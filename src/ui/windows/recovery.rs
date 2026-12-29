//! Recovery of the Secret Key: making shares, rotating the key, and putting it back from shares.

use crate::recovery::share::{self, MAX_SHARES, RecoveryError};
use crate::ui::App;
use crate::ui::screens::{export_dir, save_kit};
use crate::ui::secret::{SecretText, SecretUi};
use crate::ui::state::{Made, RecoveryUi};
use crate::ui::theme::{danger, good, ink, muted};
use crate::ui::widgets::primary_button;
use crate::ui::widgets::tonal_button;
use crate::vault::{RecoveryInfo, stored_account_id_here, write_private};
use eframe::egui::{self, RichText};
use zeroize::Zeroizing;

/// What the person did in the window this frame, applied once the window is drawn.
enum Act {
    None,
    Close,
    Make,
    Rotate,
    Recover,
    Copy(Zeroizing<String>, &'static str),
    SaveShares,
    SaveKit,
    UseKey,
}

fn tick(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.label(RichText::new(text).size(12.0).color(color));
}

impl App {
    pub(in crate::ui) fn recovery_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.recovery_ui.take() else {
            return;
        };
        let mut act = Act::None;
        let mut open = true;
        let title = match &state {
            RecoveryUi::Create { .. } => t!("Secret Key recovery shares", "Quote di recupero della Secret Key"),
            RecoveryUi::Rotate { .. } => t!("Rotate the Secret Key", "Ruota la Secret Key"),
            RecoveryUi::Recover { .. } => t!(
                "Recover the Secret Key from shares",
                "Recupera la Secret Key dalle quote"
            ),
        };
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(520.0);
                match &mut state {
                    RecoveryUi::Create {
                        threshold,
                        total,
                        password,
                        error,
                        made,
                    } => match made {
                        None => {
                            let about = t!(
                                "Split the Secret Key into shares to give to different people or places. Recovering \
                                 it takes the threshold number of shares and the master password: the shares alone \
                                 open nothing, they are worth as much as a lost Emergency Kit.",
                                "Dividi la Secret Key in quote da affidare a persone o a luoghi diversi. Per \
                                 recuperarla servono la soglia di quote e la password principale: le quote da sole \
                                 non aprono nulla, valgono quanto un Kit di emergenza smarrito."
                            );
                            tick(ui, about, muted());
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(t!("Shares to make", "Quote da creare"));
                                ui.add(egui::DragValue::new(total).range(2..=MAX_SHARES));
                                ui.label(t!("of which needed", "di cui ne servono"));
                                *threshold = (*threshold).clamp(2, *total);
                                ui.add(egui::DragValue::new(threshold).range(2..=*total));
                            });
                            ui.add_space(6.0);
                            ui.label(t!(
                                "Confirm with the master password",
                                "Conferma con la password principale"
                            ));
                            ui.secret_edit(egui::TextEdit::singleline(password).password(true).desired_width(260.0));
                            if let Some(e) = error {
                                ui.label(RichText::new(e.as_str()).color(danger()));
                            }
                            let again = t!(
                                "Making shares again does not cancel the old ones: to make them useless, rotate the \
                                 Secret Key.",
                                "Rifare le quote non annulla le vecchie: per renderle inutili ruota la Secret Key."
                            );
                            tick(ui, again, muted());
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if primary_button(ui, t!("Make the shares", "Crea le quote")).clicked() {
                                    act = Act::Make;
                                }
                                if ui.button(t!("Cancel", "Annulla")).clicked() {
                                    act = Act::Close;
                                }
                            });
                        }
                        Some(m) => {
                            let head = tf!(
                                "Set {} · {} of {} shares needed",
                                "Insieme {} · servono {} quote su {}",
                                m.set,
                                threshold,
                                total
                            );
                            ui.label(RichText::new(head).family(crate::ui::theme::semibold()).color(ink()));
                            let hand_out = t!(
                                "Give each share to a different person, or keep it in a different place. They are \
                                 shown only now and are not kept in the vault.",
                                "Dai ogni quota a una persona diversa, o conservala in un luogo diverso. Vengono \
                                 mostrate solo ora e non restano nell'archivio."
                            );
                            tick(ui, hand_out, muted());
                            ui.add_space(6.0);
                            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                for (i, s) in m.shares.iter().enumerate() {
                                    let n = tf!("Share {} of {}", "Quota {} di {}", i + 1, m.shares.len());
                                    ui.label(RichText::new(n).color(ink()));
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(s.as_str()).monospace().size(11.0).color(ink()));
                                        if tonal_button(ui, None, t!("Copy", "Copia")).clicked() {
                                            act = Act::Copy(s.clone(), t!("Share", "Quota"));
                                        }
                                    });
                                }
                            });
                            if let Some(msg) = &m.saved {
                                tick(ui, msg, muted());
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .button(t!(
                                        "Save each share to a file in Downloads",
                                        "Salva ogni quota in un file nei Download"
                                    ))
                                    .clicked()
                                {
                                    act = Act::SaveShares;
                                }
                                if primary_button(ui, t!("Done", "Fatto")).clicked() {
                                    act = Act::Close;
                                }
                            });
                        }
                    },
                    RecoveryUi::Rotate {
                        password,
                        error,
                        new_key,
                    } => match new_key {
                        None => {
                            let about = t!(
                                "Makes a new Secret Key. The old Emergency Kit and every recovery share stop working, \
                                 and your other devices will need the new key. Copies of the vault file made before \
                                 still open with the old one.",
                                "Genera una nuova Secret Key. Il vecchio Kit di emergenza e tutte le quote di recupero \
                                 smettono di funzionare, e gli altri dispositivi dovranno inserire la nuova chiave. Le \
                                 copie del file archivio fatte prima restano apribili con la vecchia."
                            );
                            tick(ui, about, muted());
                            ui.add_space(8.0);
                            ui.label(t!(
                                "Confirm with the master password",
                                "Conferma con la password principale"
                            ));
                            ui.secret_edit(egui::TextEdit::singleline(password).password(true).desired_width(260.0));
                            if let Some(e) = error {
                                ui.label(RichText::new(e.as_str()).color(danger()));
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if primary_button(ui, t!("Prepare new key", "Prepara nuova chiave")).clicked()
                                    && let Some(s) = &self.session {
                                    if s.verify_password(password) {
                                        *new_key = Some(s.prepare_rotation());
                                        *error = None;
                                    } else {
                                        *error = Some(t!("Wrong master password", "Password principale errata").into());
                                    }
                                }
                                if ui.button(t!("Cancel", "Annulla")).clicked() {
                                    act = Act::Close;
                                }
                            });
                        }
                        Some(key) => {
                            let head = t!("New Secret Key", "Nuova Secret Key");
                            ui.label(RichText::new(head).family(crate::ui::theme::semibold()).color(ink()));
                            ui.label(RichText::new(key.as_str()).monospace().size(16.0).color(ink()));
                            tick(ui, t!(
                                "Save this key separately. Downloads are unencrypted. The current key stays active until you confirm.",
                                "Conserva la chiave separatamente. Il file nei Download è in chiaro. La chiave attuale resta valida fino alla conferma."
                            ), muted());
                            if let Some(e) = error {
                                ui.label(RichText::new(e.as_str()).color(danger()));
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button(t!("Copy", "Copia")).clicked() {
                                    act = Act::Copy(key.clone(), "Secret Key");
                                }
                                if ui
                                    .button(t!("Save the kit to Downloads", "Salva il kit nei Download"))
                                    .clicked()
                                {
                                    act = Act::SaveKit;
                                }
                            });
                            ui.add_space(8.0);
                            if primary_button(ui, t!("I saved the key, activate it", "Ho salvato la chiave, attivala")).clicked() {
                                act = Act::Rotate;
                            }
                        }
                    },
                    RecoveryUi::Recover {
                        text,
                        error,
                        key,
                        found,
                    } => {
                        let about = t!(
                            "Paste the shares (one per line, or the contents of the files you saved). You need the \
                             threshold shown on the shares; then you enter the master password as usual.",
                            "Incolla le quote (una per riga, oppure il contenuto dei file che hai salvato). Servono la \
                             soglia indicata dalle quote; poi inserirai la password principale come al solito."
                        );
                        tick(ui, about, muted());
                        ui.add_space(6.0);
                        let edit = ui.secret_edit(
                            egui::TextEdit::multiline(text)
                                .desired_rows(6)
                                .desired_width(f32::INFINITY)
                                .font(egui::TextStyle::Monospace),
                        );
                        if edit.changed() {
                            *found = share::find_shares(text).len();
                            *error = None;
                            *key = None;
                        }
                        tick(ui, &tf!("Shares found: {found}", "Quote trovate: {found}"), muted());
                        if let Some(e) = error {
                            ui.label(RichText::new(e.as_str()).color(danger()));
                        }
                        if let Some(k) = key {
                            ui.add_space(6.0);
                            let head = t!("Secret Key rebuilt", "Secret Key ricostruita");
                            ui.label(RichText::new(head).family(crate::ui::theme::semibold()).color(ink()));
                            ui.label(RichText::new(k.as_str()).monospace().size(16.0).color(good()));
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if key.is_some() {
                                if primary_button(ui, t!("Use this Secret Key", "Usa questa Secret Key")).clicked() {
                                    act = Act::UseKey;
                                }
                            } else if primary_button(ui, t!("Rebuild", "Ricostruisci")).clicked() {
                                act = Act::Recover;
                            }
                            if ui.button(t!("Cancel", "Annulla")).clicked() {
                                act = Act::Close;
                            }
                        });
                    }
                }
            });
        if !open {
            act = Act::Close;
        }
        let keep = self.apply_recovery_act(act, &mut state, ctx);
        if keep {
            self.recovery_ui = Some(state);
        }
    }

    /// Carry out what the person asked for. Returns whether the window stays open.
    fn apply_recovery_act(&mut self, act: Act, state: &mut RecoveryUi, ctx: &egui::Context) -> bool {
        match (act, state) {
            (Act::None, _) => {}
            (Act::Close, _) => return false,
            (Act::Copy(text, what), _) => _ = self.copy(ctx, &text, what),
            (
                Act::Make,
                RecoveryUi::Create {
                    threshold,
                    total,
                    password,
                    error,
                    made,
                },
            ) => {
                *error = None;
                let Some(s) = self.session.as_mut().filter(|s| s.rollback.is_none() && s.persist) else {
                    *error = Some(t!("The vault is not available", "L'archivio non è disponibile").into());
                    return true;
                };
                if !s.verify_password(password) {
                    *error = Some(t!("Wrong master password", "Password principale errata").into());
                    return true;
                }
                match share::create(&s.secret_key, *threshold, *total) {
                    Ok(set) => {
                        let label: String = set.set.iter().map(|b| format!("{b:02x}")).collect();
                        s.data.recovery = Some(RecoveryInfo {
                            set: label.clone(),
                            threshold: *threshold,
                            total: *total,
                            created: crate::time::now(),
                        });
                        *made = Some(Made {
                            set: label,
                            shares: set.shares.into_iter().map(Zeroizing::new).collect(),
                            saved: None,
                        });
                        password.clear();
                        self.save();
                    }
                    Err(e) => *error = Some(e.message()),
                }
            }
            (
                Act::SaveShares,
                RecoveryUi::Create {
                    threshold,
                    made: Some(m),
                    ..
                },
            ) => {
                let name = self.data().map(|d| d.account_name.clone()).unwrap_or_default();
                let dir = match export_dir() {
                    Ok(d) => d,
                    Err(e) => {
                        m.saved = Some(e);
                        return true;
                    }
                };
                let total = m.shares.len();
                let mut saved = 0;
                let mut failure = None;
                for (i, s) in m.shares.iter().enumerate() {
                    let n = i + 1;
                    let path = dir.join(tf!(
                        "Scrigno - recovery share {n} of {total} - {}.txt",
                        "Scrigno - quota di recupero {n} di {total} - {}.txt",
                        m.set
                    ));
                    let (set, share) = (&m.set, s.as_str());
                    let text = tf!(
                        "SCRIGNO RECOVERY SHARE\n\nAccount: {name}\nShare {n} of {total} (set {set}). {threshold} shares \
                         are needed to recover the Secret Key; on its own this share opens nothing.\n\n{share}\n\n\
                         Keep this sheet away from the other shares. To recover: on the lock screen choose “I lost the \
                         Secret Key” and paste the shares.\n",
                        "QUOTA DI RECUPERO DI SCRIGNO\n\nAccount: {name}\nQuota {n} di {total} (insieme {set}). Servono \
                         {threshold} quote per recuperare la Secret Key; da sola questa quota non apre nulla.\n\n\
                         {share}\n\nConserva questo foglio lontano dalle altre quote. Per recuperare: nella schermata \
                         di blocco scegli «Ho perso la Secret Key» e incolla le quote.\n"
                    );
                    match write_private(&path, &text) {
                        Ok(()) => saved += 1,
                        Err(e) => failure = Some(tf!("Could not save: {e}", "Impossibile salvare: {e}")),
                    }
                }
                let dir = dir.display();
                m.saved = Some(failure.unwrap_or_else(|| match saved {
                    1 => tf!("Saved 1 file in {dir}", "Salvato 1 file in {dir}"),
                    _ => tf!("Saved {saved} files in {dir}", "Salvati {saved} file in {dir}"),
                }));
            }
            (
                Act::Rotate,
                RecoveryUi::Rotate {
                    password,
                    error,
                    new_key,
                },
            ) => {
                *error = None;
                let Some(s) = self.session.as_mut().filter(|s| s.persist) else {
                    *error = Some(t!("The vault is not available", "L'archivio non è disponibile").into());
                    return true;
                };
                let Some(key) = new_key.clone() else { return true };
                match s.rotate_secret_key(password, key) {
                    Ok(_) => {
                        if !s.data.settings.backup_dir.trim().is_empty() {
                            self.toast(t!(
                                "Backups already made still open with the old Secret Key: delete them if you no \
                                 longer want them",
                                "I backup già fatti restano apribili con la vecchia Secret Key: eliminali se non li \
                                 vuoi più"
                            ));
                        } else {
                            self.toast(t!("New Secret Key activated", "Nuova Secret Key attivata"));
                        }
                        password.clear();
                        self.refresh_device_key();
                        self.sync_agent();
                        return false;
                    }
                    Err(e) => *error = Some(e),
                }
            }
            (Act::SaveKit, RecoveryUi::Rotate { new_key: Some(key), .. }) => {
                let name = self.data().map(|d| d.account_name.clone()).unwrap_or_default();
                self.toast(save_kit(&name, key));
            }
            (Act::Recover, RecoveryUi::Recover { text, error, key, .. }) => {
                *error = None;
                let found = share::find_shares(text);
                match share::recover(&found) {
                    Ok(norm) => {
                        // the shares must be for the vault that is here
                        if stored_account_id_here().is_some_and(|id| norm[2..8] != id) {
                            *error = Some(
                                t!(
                                    "These shares belong to another account",
                                    "Queste quote appartengono a un altro account"
                                )
                                .into(),
                            );
                        } else {
                            *key = Some(Zeroizing::new(crate::crypto::format_secret_key(&norm)));
                        }
                    }
                    Err(RecoveryError::NotEnough { have: 0, need }) => {
                        *error = Some(tf!(
                            "No shares found in the pasted text (at least {need} are needed)",
                            "Non ho trovato quote nel testo incollato (servono almeno {need})"
                        ));
                    }
                    Err(e) => *error = Some(e.message()),
                }
            }
            (Act::UseKey, RecoveryUi::Recover { key: Some(k), .. }) => {
                self.sk_input.set(k);
                self.focus_unlock = true;
                self.remember_device = false;
                self.toast(t!(
                    "Secret Key entered: now type the master password",
                    "Secret Key inserita: ora scrivi la password principale"
                ));
                return false;
            }
            _ => {}
        }
        true
    }

    pub(in crate::ui) fn open_recover(&mut self) {
        self.recovery_ui = Some(RecoveryUi::Recover {
            text: SecretText::for_key(),
            error: None,
            key: None,
            found: 0,
        });
    }

    pub(in crate::ui) fn open_make_shares(&mut self) {
        self.recovery_ui = Some(RecoveryUi::Create {
            threshold: 3,
            total: 5,
            password: SecretText::new(),
            error: None,
            made: None,
        });
    }

    pub(in crate::ui) fn open_rotate(&mut self) {
        self.recovery_ui = Some(RecoveryUi::Rotate {
            password: SecretText::new(),
            error: None,
            new_key: None,
        });
    }
}
