//! Create-account screen.

use crate::generator;
use crate::ui::App;
use crate::ui::secret::SecretUi;
use crate::ui::state::Screen;
use crate::ui::theme::{danger, ink, muted, semibold, strength_color};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{primary_button_full, strength_bar, text_button};
use crate::vault::{Session, vault_exists};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn create_screen(&mut self, ui: &mut egui::Ui) {
        let brand = self.brand;
        let blocked = self.modal_open();
        let min = crate::vault::password::MIN_CHARS;
        let mut create = false;
        let mut restore = false;
        let mut back = false;
        let has_vault = vault_exists();
        let error = self.create_error.clone();
        let (name, pw1, pw2) = (&mut self.create_name, &mut self.create_pw, &mut self.create_pw2);
        Self::centered_card(ui, &brand, 420.0, |ui| {
            if blocked {
                ui.disable();
            }
            ui.label(
                RichText::new(t!("Create a local vault", "Crea un archivio locale"))
                    .size(26.0)
                    .family(semibold())
                    .color(ink()),
            );
            ui.label(RichText::new(t!("Choose a password, then save your Emergency Kit. You need both to open the vault on another device.", "Scegli una password e salva il Kit di emergenza. Servono entrambi per aprire l’archivio su un altro dispositivo.")).color(muted()));
            if has_vault {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(t!(
                        "Warning: a vault already exists. Creating a new one replaces it.",
                        "Attenzione: esiste già un archivio. Crearne uno nuovo lo sostituisce."
                    ))
                    .color(danger()),
                );
                check_box(
                    ui,
                    &mut self.create_confirm_replace,
                    t!(
                        "I understand: the existing vault is replaced (a copy is kept, vault.scrigno.before-create-…)",
                        "Ho capito: l'archivio esistente viene sostituito (ne resta una copia, \
                         vault.scrigno.before-create-…)"
                    ),
                );
            }
            ui.add_space(14.0);
            let name_label = ui.label(
                RichText::new(t!("Account alias", "Nome locale"))
                    .size(13.0)
                    .family(semibold())
                    .color(muted()),
            );
            let alias = ui
                .add(
                    egui::TextEdit::singleline(name)
                        .desired_width(f32::INFINITY)
                        .hint_text(t!("Personal", "Personale")),
                )
                .labelled_by(name_label.id);
            ui.label(
                RichText::new(t!(
                    "Visible even when locked. Avoid personal details.",
                    "Visibile anche con l’archivio bloccato. Evita dati personali."
                ))
                .size(12.5)
                .color(muted()),
            );
            ui.add_space(6.0);
            let pw_label = ui.label(
                RichText::new(t!("Master password", "Password principale"))
                    .size(13.0)
                    .family(semibold())
                    .color(muted()),
            );
            let first = ui
                .secret_edit(
                    egui::TextEdit::singleline(pw1)
                        .password(true)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(pw_label.id);
            if !pw1.is_empty() {
                let (st, pct) = generator::strength_of(pw1);
                ui.horizontal(|ui| {
                    strength_bar(ui, st, pct, 260.0);
                    ui.label(RichText::new(st.label()).color(strength_color(st)));
                });
            }
            let repeat_label = ui.label(
                RichText::new(t!("Confirm password", "Conferma password"))
                    .size(13.0)
                    .family(semibold())
                    .color(muted()),
            );
            let second = ui
                .secret_edit(
                    egui::TextEdit::singleline(pw2)
                        .password(true)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(repeat_label.id);
            if alias.changed() || first.changed() || second.changed() {
                self.create_error = None;
            }
            ui.label(
                RichText::new(tf!(
                    "Use a unique passphrase of at least {min} characters. It cannot be recovered.",
                    "Usa una frase unica di almeno {min} caratteri. Se la dimentichi, non puoi recuperarla."
                ))
                .size(12.0)
                .color(muted()),
            );
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if alias.lost_focus() {
                    first.request_focus();
                } else if first.lost_focus() {
                    second.request_focus();
                } else if second.lost_focus() {
                    create = true;
                }
            }
            if let Some(e) = &error {
                ui.label(RichText::new(e).color(danger()));
            }
            ui.add_space(12.0);
            ui.spacing_mut().interact_size.y = 42.0;
            if primary_button_full(ui, t!("Continue to Emergency Kit", "Continua al Kit di emergenza")).clicked() {
                create = true;
            }
            ui.spacing_mut().interact_size.y = 36.0;
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if has_vault && text_button(ui, t!("Cancel", "Annulla")).clicked() {
                    back = true;
                }
                if text_button(ui, t!("I have a backup: restore it", "Ho già un backup: ripristina")).clicked() {
                    restore = true;
                }
            });
            Self::language_footer(ui);
        });
        if blocked {
            return;
        }
        if restore || back {
            self.create_pw.clear();
            self.create_pw2.clear();
            self.create_confirm_replace = false;
            self.create_error = None;
        }
        if restore {
            self.open_restore();
        }
        if back {
            self.screen = Screen::Lock;
        }
        if create {
            let name = self.create_name.trim().to_string();
            if name.is_empty() {
                self.create_error = Some(t!("Enter a name for the account", "Inserisci un nome per l'account").into());
            } else if has_vault && !self.create_confirm_replace {
                self.create_error = Some(
                    t!(
                        "Confirm that the existing vault will be replaced",
                        "Conferma che l'archivio esistente verrà sostituito"
                    )
                    .into(),
                );
            } else if let Err(e) = crate::vault::password::check(&self.create_pw) {
                self.create_error = Some(e);
            } else if self.create_pw != self.create_pw2 {
                self.create_error = Some(t!("The passwords do not match", "Le password non coincidono").into());
            } else {
                match Session::prepare_create(&name, &self.create_pw, has_vault && self.create_confirm_replace) {
                    Ok(s) => {
                        self.create_pw.clear();
                        self.create_pw2.clear();
                        self.create_error = None;
                        self.create_confirm_replace = false;
                        self.session = Some(s);
                        self.kit_saved = false;
                        self.kit_message = None;
                        self.remember_device = false;
                        self.show_secret_key = false;
                        self.activity.touch();
                        self.screen = Screen::EmergencyKit;
                    }
                    Err(e) => {
                        self.create_error = Some(tf!(
                            "Could not create the vault: {e}",
                            "Impossibile creare l'archivio: {e}"
                        ))
                    }
                }
            }
        }
    }
}
