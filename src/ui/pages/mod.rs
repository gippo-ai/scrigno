//! Full pages that replace the item list and detail pane.

mod backup_settings;
mod breach_check;
mod cli_settings;
mod home;
mod home_facts;
mod recovery_settings;
mod settings;
mod ssh_agent;
mod watchtower;

use crate::ui::theme::{ink, muted, semibold};
use crate::ui::widgets::card_frame;
use eframe::egui::{self, Margin, RichText};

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
