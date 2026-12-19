//! The notice at the top of an item that has a problem, with the way to fix it.

use crate::ui::icons::Icon;
use crate::ui::widgets::{Tone, tonal_button};
use crate::watchtower::Issue;
use eframe::egui::{self, Align, Layout, Margin, RichText, Vec2};

/// The notice at the top of an item that has a problem, with the way to fix it. Returns whether "Edit now" was pressed.
pub(super) fn issue_banner(ui: &mut egui::Ui, issues: &[Issue]) -> bool {
    let tone = if issues.iter().any(|i| matches!(i, Issue::Breached | Issue::Expired)) {
        Tone::Danger
    } else {
        Tone::Warn
    };
    let (fg, bg) = tone.colors();
    let mut edit = false;
    egui::Frame::new()
        .fill(bg)
        // the outline gives the notice its edge where the tint alone would blur into the card (the dark theme)
        .stroke(egui::Stroke::new(1.0, fg.gamma_multiply(0.38)))
        .corner_radius(14)
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // on a narrow pane the button goes under the words
            let narrow = ui.available_width() < 440.0;
            ui.horizontal(|ui| {
                let text_w = ui.available_width() - 30.0 - if narrow { 0.0 } else { 160.0 };
                Icon::ShieldAlert.show(ui, 18.0, fg);
                ui.allocate_ui_with_layout(Vec2::new(text_w.max(100.0), 0.0), Layout::top_down(Align::Min), |ui| {
                    // the first problem is the one to fix; the others are on the Security page
                    if let Some(first) = issues.first() {
                        ui.label(RichText::new(first.about_item()).color(fg));
                    }
                    if issues.len() > 1 {
                        ui.label(
                            RichText::new(match issues.len() - 1 {
                                1 => t!(
                                    "There is one more problem: you'll find it on the Security page.",
                                    "C'è anche un altro problema: lo trovi nella pagina Sicurezza."
                                )
                                .to_string(),
                                n => tf!(
                                    "There are {n} more problems: you'll find them on the Security page.",
                                    "Ci sono anche altri {n} problemi: li trovi nella pagina Sicurezza."
                                ),
                            })
                            .size(12.5)
                            .color(fg),
                        );
                    }
                });
                if !narrow {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if tonal_button(ui, Some(Icon::Pencil), t!("Edit now", "Modifica ora")).clicked() {
                            edit = true;
                        }
                    });
                }
            });
            if narrow {
                ui.add_space(6.0);
                if tonal_button(ui, Some(Icon::Pencil), t!("Edit now", "Modifica ora")).clicked() {
                    edit = true;
                }
            }
        });
    ui.add_space(14.0);
    edit
}
