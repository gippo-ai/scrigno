//! Name a new vault.

use crate::ui::App;
use crate::ui::state::Nav;
use crate::ui::widgets::primary_button;
use crate::vault::{VaultInfo, new_id};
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
            const COLORS: [[u8; 3]; 5] = [
                [0x8e, 0x5c, 0xf7],
                [0x2e, 0xb8, 0x72],
                [0xf5, 0xa6, 0x23],
                [0xe5, 0x4b, 0x6a],
                [0x00, 0xb2, 0xc2],
            ];
            if let Some(s) = self.session.as_mut() {
                let color = COLORS[s.data.vaults.len() % COLORS.len()];
                let id = new_id();
                s.data.vaults.push(VaultInfo {
                    id: id.clone(),
                    name,
                    color,
                });
                self.nav = Nav::Vault(id);
            }
            self.save();
            self.show_new_vault = false;
        } else if !open {
            self.show_new_vault = false;
        }
    }
}
