//! Emergency kit screen: shows the new Secret Key once.

use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::theme::{ink, muted, semibold};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{group_frame, primary_button_full, tonal_button};
use crate::vault::{data_dir, write_private};
use eframe::egui::{self, Margin, RichText};
use zeroize::Zeroizing;

/// Never silently redirect a plaintext export into the vault directory.
pub(in crate::ui) fn export_dir() -> Result<std::path::PathBuf, String> {
    let dir = dirs::download_dir().filter(|d| d.is_dir() && d.canonicalize().ok() != data_dir().canonicalize().ok());
    dir.ok_or_else(|| {
        t!(
            "Choose a Downloads folder separate from Scrigno data.",
            "Serve una cartella Download separata dai dati di Scrigno."
        )
        .into()
    })
}

/// A rotation preview must never overwrite the kit for the still-active key.
pub(in crate::ui) fn save_kit(name: &str, key: &str) -> String {
    let dir = match export_dir() {
        Ok(d) => d,
        Err(e) => return e,
    };
    let title = t!("Emergency Kit", "Kit di emergenza");
    let id = crate::vault::new_id();
    let path = dir.join(format!("Scrigno - {title} - {}.txt", &id[..12]));
    let text = Zeroizing::new(kit_text(name, key));
    match write_private(&path, &text) {
        Ok(()) => tf!("Saved to {}", "Salvato in {}", path.display()),
        Err(e) => tf!("Could not save: {e}", "Impossibile salvare: {e}"),
    }
}

/// The Emergency Kit as a text file: the account, the Secret Key and a blank for the master password.
fn kit_text(account: &str, secret_key: &str) -> String {
    tf!(
        "SCRIGNO EMERGENCY KIT\n\nAccount: {account}\nSecret Key: {secret_key}\n\n\
         Master password: ______________________\n\n\
         Keep this sheet somewhere safe. Without the master password and the Secret Key the vault cannot be \
         opened.\n",
        "KIT DI EMERGENZA DI SCRIGNO\n\nAccount: {account}\nSecret Key: {secret_key}\n\n\
         Password principale: ______________________\n\n\
         Conserva questo foglio in un posto sicuro. Senza password principale e Secret Key l'archivio non si \
         può aprire.\n"
    )
}

impl App {
    pub(in crate::ui) fn kit_screen(&mut self, ui: &mut egui::Ui) {
        let brand = self.brand;
        let Some(s) = &self.session else { return };
        let sk = s.secret_key.clone();
        let name = s.data.account_name.clone();
        let mut copy = false;
        let mut save = false;
        let mut cont = false;
        let mut cancel = false;
        let msg = self.kit_message.clone();
        let saved = &mut self.kit_saved;
        Self::centered_card(ui, &brand, 520.0, |ui| {
            ui.label(
                RichText::new(t!("Your Emergency Kit", "Il tuo Kit di emergenza"))
                    .size(26.0)
                    .family(semibold())
                    .color(ink()),
            );
            let about = t!(
                "Keep this key separate from the vault. If you lose it and have no recovery shares, you may lose access.",
                "Conserva la chiave separatamente dall’archivio. Se la perdi e non hai quote di recupero, potresti perdere l’accesso."
            );
            ui.label(RichText::new(about).color(muted()));
            ui.add_space(12.0);
            ui.label(RichText::new("Account").color(muted()));
            ui.label(RichText::new(&name).family(semibold()).color(ink()));
            ui.add_space(8.0);
            ui.label(RichText::new("Secret Key").color(muted()));
            group_frame().inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let display = if self.show_secret_key {
                        sk.as_str()
                    } else {
                        "A3-••••••-••••••-•••••-•••••-•••••-•••••"
                    };
                    ui.label(RichText::new(display).monospace().size(15.0).color(ink()));
                    let (icon, tip) = if self.show_secret_key {
                        (Icon::EyeOff, t!("Hide", "Nascondi"))
                    } else {
                        (Icon::Eye, t!("Show", "Mostra"))
                    };
                    if crate::ui::widgets::icon_button(ui, icon, tip).clicked() {
                        self.show_secret_key = !self.show_secret_key;
                    }
                });
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(t!(
                    "The downloaded file is unencrypted. Move it to a safe place.",
                    "Il file nei Download è in chiaro. Spostalo in un luogo sicuro."
                ))
                .color(crate::ui::theme::warn()),
            );
            ui.horizontal_wrapped(|ui| {
                if tonal_button(ui, Some(Icon::Copy), t!("Copy Secret Key", "Copia Secret Key")).clicked() {
                    copy = true;
                }
                if tonal_button(
                    ui,
                    Some(Icon::Download),
                    t!("Save the kit to Downloads", "Salva il kit nei Download"),
                )
                .clicked()
                {
                    save = true;
                }
            });
            if let Some(m) = &msg {
                ui.label(RichText::new(m).color(muted()));
            }
            ui.add_space(10.0);
            check_box(
                ui,
                &mut self.remember_device,
                t!("Save in the system keychain", "Salva nel portachiavi di sistema"),
            );
            check_box(
                ui,
                saved,
                t!("I have saved my Secret Key", "Ho salvato la mia Secret Key"),
            );
            ui.add_space(8.0);
            let ok = *saved;
            ui.add_enabled_ui(ok, |ui| {
                if primary_button_full(ui, t!("Create vault", "Crea archivio")).clicked() {
                    cont = true;
                }
            });
            cancel = crate::ui::widgets::text_button(ui, t!("Cancel setup", "Annulla configurazione")).clicked();
        });
        if cancel {
            self.lock();
            return;
        }
        if copy {
            let ctx = ui.ctx().clone();
            self.copy(&ctx, &sk, "Secret Key");
        }
        if save {
            self.kit_message = Some(save_kit(&name, &sk));
        }
        if cont && let Some(mut s) = self.session.take() {
            match s.finish_create(self.remember_device) {
                Ok(()) => self.after_unlock(s),
                Err(e) => {
                    self.kit_message = Some(e.to_string());
                    self.session = Some(s);
                }
            }
        }
    }
}
