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
        let brand = self.brand.clone();
        let mut create = false;
        let mut restore = false;
        let mut back = false;
        let has_vault = vault_exists();
        let error = self.create_error.clone();
        let (name, pw1, pw2) = (&mut self.create_name, &mut self.create_pw, &mut self.create_pw2);
        Self::centered_card(ui, &brand, 420.0, |ui| {
            ui.vertical_centered(|ui| {
                Self::logo(ui, &brand);
                ui.add_space(10.0);
                ui.label(
                    RichText::new(t!("Create your account", "Crea il tuo account"))
                        .size(26.0)
                        .family(semibold())
                        .color(ink()),
                );
                ui.label(
                    RichText::new(t!(
                        "Your data stays on this computer, encrypted with the master password and the Secret Key.",
                        "I dati restano su questo computer, cifrati con la password principale e la Secret Key.",
                    ))
                    .color(muted()),
                );
            });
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
            ui.label(
                RichText::new(t!("Email or account name", "Email o nome dell'account"))
                    .size(13.0)
                    .family(semibold())
                    .color(muted()),
            );
            ui.add(
                egui::TextEdit::singleline(name)
                    .desired_width(f32::INFINITY)
                    .hint_text(t!("name@example.com", "nome@esempio.it")),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!("Master password", "Password principale"))
                    .size(13.0)
                    .family(semibold())
                    .color(muted()),
            );
            ui.secret_edit(
                egui::TextEdit::singleline(pw1)
                    .password(true)
                    .desired_width(f32::INFINITY),
            );
            if !pw1.is_empty() {
                let (st, pct) = generator::strength_of(pw1);
                ui.horizontal(|ui| {
                    strength_bar(ui, st, pct, 260.0);
                    ui.label(RichText::new(st.label()).color(strength_color(st)));
                });
            }
            ui.label(
                RichText::new(t!("Confirm password", "Conferma password"))
                    .size(13.0)
                    .family(semibold())
                    .color(muted()),
            );
            ui.secret_edit(
                egui::TextEdit::singleline(pw2)
                    .password(true)
                    .desired_width(f32::INFINITY),
            );
            ui.label(
                RichText::new(t!(
                    "At least 10 characters. Nobody can recover it if you forget it.",
                    "Almeno 10 caratteri. Nessuno può recuperarla se la dimentichi."
                ))
                .size(12.0)
                .color(muted()),
            );
            if let Some(e) = &error {
                ui.label(RichText::new(e).color(danger()));
            }
            ui.add_space(12.0);
            if primary_button_full(ui, t!("Create account", "Crea account")).clicked() {
                create = true;
            }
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
                match Session::create(&name, &self.create_pw) {
                    Ok(s) => {
                        self.create_pw.clear();
                        self.create_pw2.clear();
                        self.create_error = None;
                        self.create_confirm_replace = false;
                        self.session = Some(s);
                        self.kit_saved = false;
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
