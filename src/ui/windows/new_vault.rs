//! Name a new vault.

use crate::ui::App;
use crate::ui::state::Nav;
use crate::ui::widgets::primary_button;
use eframe::egui;

impl App {
    pub(in crate::ui) fn new_vault_window(&mut self, ctx: &egui::Context) {
        if !self.show_new_vault {
            return;
        }
        let mut open = true;
        let mut create = false;
        let name_buf = &mut self.new_vault_name;
        egui::Window::new(t!("New vault", "Nuovo archivio"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(t!("Vault name", "Nome dell'archivio"));
                let r = ui.add(egui::TextEdit::singleline(name_buf).desired_width(280.0));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    create = true;
                }
                ui.add_space(6.0);
                if primary_button(ui, t!("Create", "Crea")).clicked() {
                    create = true;
                }
            });
        let name = self.new_vault_name.trim().to_string();
        if create && !name.is_empty() {
            if let Some(s) = self.session.as_mut() {
                self.nav = Nav::Vault(s.data.add_vault(&name));
            }
            self.save();
            self.show_new_vault = false;
        } else if !open {
            self.show_new_vault = false;
        }
    }
}
