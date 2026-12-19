//! Main screen, all of it on the grey ground: the sidebar, a top bar, and either the item list with the frosted detail
//! pane, or one full page (Home, Security, SSH agent, Settings).

mod item_list;
mod sidebar;
mod toolbar;

use crate::ui::App;
use crate::ui::paint;
use crate::ui::state::Nav;
use crate::ui::widgets::panel_frame;
use eframe::egui::{self, Margin};

/// Width of the item list column: the search box above it takes the same width.
pub(super) fn list_width(available: f32) -> f32 {
    (available * 0.385).round().clamp(300.0, 404.0)
}

/// Widest a full page grows: lines of cards stay readable on a large window.
const PAGE_MAX: f32 = 1040.0;

impl App {
    pub(in crate::ui) fn main_screen(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // one ground under the sidebar and the work area alike
        paint::backdrop(ui.painter(), ui.max_rect());
        self.sidebar(ui);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            self.toolbar(ui);
            let full_page = matches!(self.nav, Nav::Home | Nav::Watchtower | Nav::SshAgent | Nav::Settings);
            if !full_page {
                self.item_list(ui);
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::new().inner_margin(Margin {
                    left: if full_page { 24 } else { 12 },
                    right: 28,
                    top: 2,
                    bottom: if full_page { 0 } else { 24 },
                }))
                .show(ui, |ui| {
                    if !full_page {
                        panel_frame().inner_margin(Margin::same(28)).show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            self.detail_pane(ui);
                        });
                        return;
                    }
                    // a page stays at most PAGE_MAX wide, centred, however wide the window
                    let room = ui.available_rect_before_wrap();
                    let width = room.width().min(PAGE_MAX);
                    let page = egui::Rect::from_min_size(
                        egui::pos2(room.center().x - width / 2.0, room.top()),
                        egui::vec2(width, room.height()),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| match self.nav {
                        Nav::Home => self.home_page(ui),
                        Nav::Watchtower => self.watchtower_page(ui),
                        Nav::SshAgent => self.agent_page(ui),
                        _ => self.settings_page(ui),
                    });
                });
        });
        self.new_item_window(&ctx);
        self.generator_window(&ctx);
        self.new_vault_window(&ctx);
        self.export_window(&ctx);
        self.git_window(&ctx);
        self.delete_window(&ctx);
    }
}
