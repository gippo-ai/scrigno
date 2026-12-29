//! Full pages that replace the item list and detail pane.

mod backup_settings;
mod breach_check;
mod browser_settings;
mod cli_settings;
mod home;
mod home_facts;
mod home_list;
mod home_overview;
mod import_settings;
mod merge_settings;
mod quick_settings;
mod recovery_settings;
mod settings;
mod ssh_agent;
mod update_settings;
mod watchtower;

use crate::ui::theme::{ink, muted, semibold};
use crate::ui::widgets::card_frame;
use eframe::egui::{self, Align, Layout, Margin, RichText, Vec2};

/// Width of the label column of a settings row: the controls of every card start on one line.
const LABEL_COLUMN: f32 = 236.0;

fn page_title(ui: &mut egui::Ui, title: &str, sub: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(title)
            .size(28.0)
            .family(semibold())
            .color(ink())
            .extra_letter_spacing(-0.5),
    );
    ui.label(RichText::new(sub).size(14.5).color(muted()));
    ui.add_space(20.0);
}

fn settings_card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    card_frame().inner_margin(Margin::same(20)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).size(16.0).family(semibold()).color(ink()));
        ui.add_space(8.0);
        add(ui);
    });
    ui.add_space(14.0);
}

/// A settings row: `label` in the label column, centred on the control's height, and the controls after it.
fn setting_row<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let size = Vec2::new(LABEL_COLUMN, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(size);
            ui.add(egui::Label::new(RichText::new(label).color(ink())).wrap());
        });
        add(ui)
    })
    .inner
}
