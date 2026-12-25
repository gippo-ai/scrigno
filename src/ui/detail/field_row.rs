//! One labelled value with copy and show/hide: the label in a column of its own, the value beside it.

use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::theme::{ink, line, muted};
use crate::ui::widgets::{icon_button, masked};
use eframe::egui::{self, Align, Layout, Margin, RichText, Stroke, Vec2};

const SEPARATORS: &str = "field-row-separators";

/// A white group of rows. Each row reports where its divider goes; the group draws all of them but the last, so no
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
    let x = ui.min_rect().x_range().shrink(16.0);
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

/// Width of the label column: every row of every item puts its value at the same place, so two items read alike.
pub(super) const LABEL_W: f32 = 136.0;
/// Under this width of row the label goes above its value.
const STACK_BELOW: f32 = 380.0;

/// Lays out one row of a group: the label in its column (or above, on a narrow pane), then `value` in the room that
/// is left before `actions`, which sit at the row's end. `actions_w` is the room the actions take.
pub(super) fn labelled_row(
    ui: &mut egui::Ui,
    name: &str,
    actions_w: f32,
    value: impl FnOnce(&mut egui::Ui),
    actions: impl FnOnce(&mut egui::Ui),
) {
    let row = egui::Frame::new()
        .inner_margin(Margin::symmetric(16, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let stacked = ui.available_width() < STACK_BELOW;
            let label = RichText::new(name).size(13.0).color(muted());
            // from the top, so the label, the first line of the value and the actions share one line however many
            // lines the value takes
            ui.horizontal_top(|ui| {
                ui.set_min_height(36.0);
                if !stacked {
                    ui.allocate_ui_with_layout(Vec2::new(LABEL_W, 36.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(LABEL_W);
                        ui.add_space(10.0);
                        ui.add(egui::Label::new(label.clone()).truncate());
                    });
                }
                let text_w = (ui.available_width() - actions_w - 8.0).max(100.0);
                ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(text_w);
                    if stacked {
                        ui.add_space(3.0);
                        ui.label(label.clone());
                    } else {
                        ui.add_space(8.0);
                    }
                    value(ui);
                    ui.add_space(if stacked { 3.0 } else { 8.0 });
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    actions(ui);
                });
            });
        });
    row_ends(ui, row.response.rect.bottom());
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
        labelled_row(
            ui,
            &name,
            if can_toggle { 78.0 } else { 38.0 },
            |ui| {
                let text = match shown {
                    false => masked(value),
                    true if mono && !concealed => glance(value),
                    true => value.to_string(),
                };
                let size = if !shown {
                    17.0
                } else if mono {
                    13.0
                } else {
                    14.5
                };
                let rt = RichText::new(text).color(ink()).size(size);
                let label = egui::Label::new(if mono || (concealed && shown) {
                    rt.monospace()
                } else {
                    rt
                });
                // a hidden value is only dots: it is cut, never wrapped
                ui.add(if shown { label.wrap() } else { label.truncate() });
            },
            |ui| {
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
            },
        );
        if copy {
            let ctx = ui.ctx().clone();
            self.copy(&ctx, value, label);
        }
        if toggle && !self.revealed.remove(key) {
            self.revealed.insert(key.to_string());
        }
    }
}

/// A public value as it is shown: a post-quantum public key is 1,800 characters that nobody reads and that would push
/// everything else off the page, so it is cut (visibly). Copying takes all of it.
pub(super) fn glance(value: &str) -> String {
    // the longest RSA key is under this
    const WHOLE: usize = 800;
    if value.chars().count() <= WHOLE {
        value.to_string()
    } else {
        crate::textsafe::short(value, 160)
    }
}

#[cfg(test)]
mod tests {
    use super::glance;
    use crate::ssh::keys::generate;
    use crate::vault::KeyGenType;

    #[test]
    fn only_a_very_long_public_key_is_cut_when_shown() {
        for (kind, cut) in [
            (KeyGenType::Ed25519, false),
            (KeyGenType::Rsa, false),
            (KeyGenType::PostQuantum, true),
        ] {
            let key = generate(kind, 4096, "me@laptop").unwrap().public_key.clone();
            assert_eq!(glance(&key) != key, cut, "{kind:?}");
        }
    }
}
