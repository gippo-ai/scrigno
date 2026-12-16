//! Emergency kit screen: shows the new Secret Key once.

use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::theme::{ink, muted, semibold};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{group_frame, primary_button_full, tonal_button};
use crate::vault::{data_dir, write_private};
use eframe::egui::{self, Margin, RichText};

/// The name of the Emergency Kit file saved in Downloads.
pub(in crate::ui) fn kit_file_name() -> &'static str {
    t!("Scrigno - Emergency Kit.txt", "Scrigno - Kit di emergenza.txt")
}

/// The Emergency Kit as a text file: the account, the Secret Key and a blank for the master password.
pub(in crate::ui) fn kit_text(account: &str, secret_key: &str) -> String {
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
        let brand = self.brand.clone();
        let Some(s) = &self.session else { return };
        let sk = s.secret_key.clone();
        let name = s.data.account_name.clone();
        let mut copy = false;
        let mut save = false;
        let mut cont = false;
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
                "The Secret Key is combined with your master password to encrypt your data. Keep it somewhere safe: \
                 you will need it to open the vault on another computer.",
                "La Secret Key si unisce alla password principale per cifrare i tuoi dati. Conservala in un posto \
                 sicuro: servirà per aprire l'archivio su un altro computer."
            );
            ui.label(RichText::new(about).color(muted()));
            ui.add_space(12.0);
            ui.label(RichText::new("Account").color(muted()));
            ui.label(RichText::new(&name).family(semibold()).color(ink()));
            ui.add_space(8.0);
            ui.label(RichText::new("Secret Key").color(muted()));
            group_frame().inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(sk.as_str()).monospace().size(17.0).color(ink()));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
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
                saved,
                t!("I have saved my Secret Key", "Ho salvato la mia Secret Key"),
            );
            ui.add_space(8.0);
            let ok = *saved;
            ui.add_enabled_ui(ok, |ui| {
                if primary_button_full(ui, t!("Open Scrigno", "Apri Scrigno")).clicked() {
                    cont = true;
                }
            });
        });
        if copy {
            let ctx = ui.ctx().clone();
            self.copy(&ctx, &sk, "Secret Key");
        }
        if save {
            let path = dirs::download_dir().unwrap_or_else(data_dir).join(kit_file_name());
            let text = kit_text(&name, &sk);
            self.kit_message = Some(match write_private(&path, &text) {
                Ok(_) => tf!("Saved to {}", "Salvato in {}", path.display()),
                Err(e) => tf!("Could not save: {e}", "Impossibile salvare: {e}"),
            });
        }
        if cont && let Some(s) = self.session.take() {
            self.after_unlock(s);
        }
    }
}
