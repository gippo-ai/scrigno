//! Pop-up windows, one per file.

mod cli_approval;
mod delete_item;
mod generator;
mod git_signing;
mod new_item;
mod new_vault;
mod recovery;
mod restore;
mod rollback;
mod ssh_approval;
mod ssh_export;

use crate::ui::App;
use crate::ui::state::Screen;
use crate::ui::theme::{NAVY, is_dark};
use eframe::egui::{self, Color32};

impl App {
    /// Whether a pop-up window that asks for the person's attention is open.
    pub(in crate::ui) fn modal_open(&self) -> bool {
        self.show_new_item
            || self.gen_open
            || self.show_new_vault
            || self.export.is_some()
            || self.git_snippet_for.is_some()
            || self.confirm_delete.is_some()
            || self.restore_ui.is_some()
            || self.recovery_ui.is_some()
    }

    /// Dims the page behind an open pop-up window so the two do not read as one tangle of text. It only paints: the
    /// page stays usable. Called before the windows, so they are drawn above it.
    pub(in crate::ui) fn scrim(&self, ctx: &egui::Context) {
        // outside the vault only the restore and recovery windows can be open (the others were closed at lock)
        let open = if self.screen == Screen::Main {
            self.modal_open()
        } else {
            self.restore_ui.is_some() || self.recovery_ui.is_some()
        };
        if !open {
            return;
        }
        let screen = ctx.content_rect();
        let color = if is_dark() {
            Color32::from_black_alpha(110)
        } else {
            NAVY.gamma_multiply(0.34)
        };
        egui::Area::new(egui::Id::unique("scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(false)
            .show(ctx, |ui| {
                ui.painter().rect_filled(screen, 0.0, color);
            });
    }
}
