//! Password generator window.

use crate::generator::{self, GenType, Separator};
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::state::GenTarget;
use crate::ui::theme::{accent_text, code_bg, ink, strength_color, warn};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{ROW_RADIUS, combo_box, primary_button, primary_icon_button, strength_bar, tonal_button};
use eframe::egui::{self, CornerRadius, Margin, RichText};

impl App {
    pub(in crate::ui) fn generator_window(&mut self, ctx: &egui::Context) {
        if !self.gen_open {
            return;
        }
        let mut open = true;
        let before = self.gen_settings.clone();
        let mut use_it = false;
        let mut copy = false;
        let mut regen = false;
        let value = self.gen_value.clone();
        let bits = self.gen_bits;
        let (st, pct) = generator::strength_from_bits(bits);
        let target = self.gen_target;
        let gs = &mut self.gen_settings;
        egui::Window::new(t!("Password generator", "Generatore di password"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(440.0);
                egui::Frame::new()
                    .fill(code_bg())
                    .corner_radius(CornerRadius::same(ROW_RADIUS as u8))
                    .inner_margin(Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let mut job = egui::text::LayoutJob::default();
                        for ch in value.chars() {
                            let color = if ch.is_ascii_digit() {
                                accent_text()
                            } else if ch.is_alphabetic() {
                                ink()
                            } else {
                                warn()
                            };
                            job.append(
                                &ch.to_string(),
                                0.0,
                                egui::TextFormat {
                                    font_id: egui::FontId::monospace(17.0),
                                    color,
                                    ..Default::default()
                                },
                            );
                        }
                        job.wrap.max_width = ui.available_width();
                        ui.label(job);
                    });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    strength_bar(ui, st, pct, 220.0);
                    ui.label(
                        RichText::new(format!("{} · {:.0} bit", st.label(), bits))
                            .size(12.0)
                            .color(strength_color(st)),
                    );
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(t!("Type", "Tipo"));
                    combo_box("gtype")
                        .selected_text(gs.kind.label())
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            for k in [GenType::Random, GenType::Memorable, GenType::Pin] {
                                ui.selectable_value(&mut gs.kind, k, k.label());
                            }
                        });
                });
                let (lo, hi) = gs.kind.range();
                let unit = gs.kind.unit();
                ui.horizontal(|ui| {
                    let mut chars = unit.chars();
                    let first = chars
                        .next()
                        .map(|c| c.to_uppercase().collect::<String>())
                        .unwrap_or_default();
                    ui.label(first + chars.as_str());
                    ui.spacing_mut().slider_width = 300.0;
                    ui.add(egui::Slider::new(gs.size_mut(), lo..=hi));
                });
                match gs.kind {
                    GenType::Random => {
                        check_box(ui, &mut gs.include_numbers, t!("Numbers", "Numeri"));
                        check_box(ui, &mut gs.include_symbols, t!("Symbols", "Simboli"));
                    }
                    GenType::Memorable => {
                        ui.horizontal(|ui| {
                            ui.label(t!("Separator", "Separatore"));
                            combo_box("sep").selected_text(gs.separator.label()).show_ui(ui, |ui| {
                                for s in Separator::ALL {
                                    ui.selectable_value(&mut gs.separator, s, s.label());
                                }
                            });
                        });
                        check_box(
                            ui,
                            &mut gs.capitalize,
                            t!("Capitalize one word", "Maiuscola in una parola"),
                        );
                        check_box(ui, &mut gs.full_words, t!("Whole words", "Parole intere"));
                        if gs.full_words {
                            ui.horizontal(|ui| {
                                ui.label(t!("Word language", "Lingua delle parole"));
                                ui.selectable_value(
                                    &mut gs.language,
                                    crate::generator::WordLanguage::Italiano,
                                    "Italiano",
                                );
                                ui.selectable_value(
                                    &mut gs.language,
                                    crate::generator::WordLanguage::English,
                                    "English",
                                );
                            });
                        }
                    }
                    GenType::Pin => {}
                }
                ui.add_space(8.0);
                // the answers end the window at its far side, the action last: as in every window that asks something
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // the main action depends on where the password is going
                    if target == GenTarget::DraftPassword {
                        if primary_button(ui, t!("Use this password", "Usa questa password")).clicked() {
                            use_it = true;
                        }
                        if tonal_button(ui, Some(Icon::Copy), t!("Copy", "Copia")).clicked() {
                            copy = true;
                        }
                    } else if primary_icon_button(ui, Icon::Copy, t!("Copy", "Copia")).clicked() {
                        copy = true;
                    }
                    if tonal_button(ui, Some(Icon::Refresh), t!("Regenerate", "Rigenera")).clicked() {
                        regen = true;
                    }
                });
            });
        if self.gen_settings != before {
            regen = true;
            if let Some(s) = self.session.as_mut() {
                s.data.settings.generator = self.gen_settings.clone();
            }
            self.save();
        }
        if regen {
            self.regenerate();
        }
        if copy {
            self.copy(ctx, &value, "Password");
        }
        if use_it {
            if let Some(d) = self.draft.as_mut() {
                d.item.password = value;
            }
            self.gen_open = false;
        }
        if !open {
            self.gen_open = false;
        }
    }
}
