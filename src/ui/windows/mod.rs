//! Pop-up windows, one per file.

mod browser_approval;
mod cli_approval;
mod decision;
mod delete_item;
mod details_approval;
mod first_attachment;
mod generator;
mod git_signing;
mod merge;
mod new_item;
mod new_vault;
mod passkey_approval;
mod recovery;
mod restore;
mod rollback;
mod save_approval;
mod ssh_approval;
mod ssh_export;
pub(crate) mod update;

pub(in crate::ui) use details_approval::DetailsWindow;
pub(in crate::ui) use passkey_approval::PasskeyWindow;
pub(in crate::ui) use save_approval::SaveWindow;

use crate::ui::App;
use crate::ui::state::Screen;
use crate::ui::theme::is_dark;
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
            || self.attaching.is_some()
            || self.restore_ui.is_some()
            || self.recovery_ui.is_some()
            || self.merge.offer.is_some()
            || self.updates.window
    }

    /// Dims the page behind an open pop-up window so the two do not read as one tangle of text. It only paints: the
    /// page stays usable.
    ///
    /// The veil goes on the page's own layer (`page`), after the page is drawn: windows live on the layer above, so
    /// every one of them stays bright. A veil of its own among the windows would be ordered by which one appeared
    /// first, and could end up over the window it is meant to set off.
    pub(in crate::ui) fn scrim(&self, ctx: &egui::Context, page: egui::LayerId) {
        // outside the vault only the restore, recovery and update windows can be open (the others were closed at lock)
        let open = if self.screen == Screen::Main {
            self.modal_open()
        } else {
            self.restore_ui.is_some() || self.recovery_ui.is_some() || self.updates.window
        };
        if !open {
            return;
        }
        let screen = ctx.content_rect();
        // neutral, like the veil behind a decision window: the page dims, it does not change colour
        let color = Color32::from_black_alpha(if is_dark() { 110 } else { 96 });
        ctx.layer_painter(page).rect_filled(screen, 0.0, color);
    }
}
