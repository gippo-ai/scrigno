//! One labelled value with copy and show/hide.

use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::theme::{ink, line, muted, semibold};
use crate::ui::widgets::{icon_button, masked};
use eframe::egui::{self, Align, Layout, Margin, RichText, Stroke, Vec2};

const SEPARATORS: &str = "field-row-separators";

/// A tinted group of rows. Each row reports where its divider goes; the group draws all of them but the last, so no
/// line dangles under the final row.
pub(super) fn field_group(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let id = egui::Id::unique(SEPARATORS);
    ui.data_mut(|d| d.insert_temp::<Vec<(f32, egui::Rangef)>>(id, Vec::new()));
    crate::ui::widgets::group_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui);
    });
    let lines = ui
        .data_mut(|d| d.remove_temp::<Vec<(f32, egui::Rangef)>>(id))
        .unwrap_or_default();
    for (y, x) in lines.iter().take(lines.len().saturating_sub(1)) {
        ui.painter().hline(*x, *y, Stroke::new(1.0, line()));
    }
}

/// Where the divider under a row goes (see [`field_group`]).
pub(super) fn row_ends(ui: &egui::Ui, bottom: f32) {
    let x = ui.min_rect().x_range().shrink(18.0);
    ui.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<(f32, egui::Rangef)>>(egui::Id::unique(SEPARATORS))
            .push((bottom, x))
    });
}

/// "nome utente" -> "Nome utente".
pub(super) fn sentence_case(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

impl App {
    pub(super) fn field_row(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        label: &str,
        value: &str,
        concealed: bool,
        mono: bool,
    ) {
        if value.is_empty() {
            return;
        }
        let reveal_default = self.data().map(|d| d.settings.reveal_passwords).unwrap_or(false);
        let shown = !concealed || reveal_default || self.revealed.contains(key);
        let can_toggle = concealed && !reveal_default;
        let mut copy = false;
        let mut toggle = false;
        let name = sentence_case(label);
        let row = egui::Frame::new()
            .inner_margin(Margin::symmetric(18, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let buttons = if can_toggle { 80.0 } else { 40.0 };
                    let text_w = (ui.available_width() - buttons - 8.0).max(120.0);
                    ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(text_w);
                        ui.add_space(2.0);
                        ui.label(RichText::new(&name).size(12.0).family(semibold()).color(muted()));
                        ui.add_space(3.0);
                        let text = if shown { value.to_string() } else { masked(value) };
                        let size = if !shown {
                            20.0
                        } else if mono {
                            13.0
                        } else {
                            15.0
                        };
                        let rt = RichText::new(text).color(ink()).size(size);
                        let label = egui::Label::new(if mono || (concealed && shown) {
                            rt.monospace()
                        } else {
                            rt
                        });
                        // a hidden value is only dots: it is cut, never wrapped
                        ui.add(if shown { label.wrap() } else { label.truncate() });
                        ui.add_space(2.0);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, Icon::Copy, &tf!("Copy {}", "Copia {}", label.to_lowercase())).clicked() {
                            copy = true;
                        }
                        if can_toggle {
                            let (icon, tip) = if shown {
                                (Icon::EyeOff, t!("Hide", "Nascondi"))
                            } else {
                                (Icon::Eye, t!("Show", "Mostra"))
                            };
                            if icon_button(ui, icon, tip).clicked() {
                                toggle = true;
                            }
                        }
                    });
                });
            });
        row_ends(ui, row.response.rect.bottom());
        if copy {
            let ctx = ui.ctx().clone();
            self.copy(&ctx, value, label);
        }
        if toggle && !self.revealed.remove(key) {
            self.revealed.insert(key.to_string());
        }
    }
}
