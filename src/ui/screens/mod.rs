//! Whole-window screens. Lock, create account, emergency kit and "already open" share one frame: a deep brand panel
//! on the left, and the form in a card on the right.

mod busy;
mod create;
mod emergency_kit;
mod lock;
mod main;

pub(in crate::ui) use emergency_kit::{export_dir, save_kit};

use crate::ui::App;
use crate::ui::brand::Brand;
use crate::ui::icons::Icon;
use crate::ui::paint::{self, Stop};
use crate::ui::theme::{CYAN, ELECTRIC, NAVY, VIOLET, bold};
use crate::ui::widgets::{card_frame, language_combo};
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Margin, Rect, UiBuilder, Vec2};

/// A vault dial built around the original mark. Keep the form clear of decoration.
fn brand_panel(ui: &mut egui::Ui, rect: Rect, brand: &Brand) {
    let p = ui.painter().with_clip_rect(rect);
    let midnight = Color32::from_rgb(5, 13, 39);
    paint::gradient_rrect(
        &p,
        rect,
        0.0,
        155.0,
        &[Stop(0.0, midnight), Stop(0.56, NAVY), Stop(1.0, midnight)],
    );
    let w = rect.width();
    let c = rect.center() - Vec2::new(0.0, rect.height() * 0.103);
    let radius = (w * 0.32).min(rect.height() * 0.213);
    paint::glow(&p, c, radius * 2.15, ELECTRIC.gamma_multiply(0.42));
    paint::glow(&p, rect.right_bottom(), w * 0.9, VIOLET.gamma_multiply(0.28));
    for (scale, alpha) in [(0.84, 36), (1.0, 84), (1.18, 30), (1.48, 16), (1.86, 10)] {
        p.circle_stroke(
            c,
            radius * scale,
            egui::Stroke::new(1.0, Color32::from_white_alpha(alpha)),
        );
    }
    for i in 0..96 {
        let v = Vec2::angled(std::f32::consts::TAU * i as f32 / 96.0);
        let (length, color) = if i % 8 == 0 {
            (12.0, CYAN)
        } else {
            (5.0, Color32::from_white_alpha(110))
        };
        let start = c + v * (radius - 6.0);
        p.line_segment([start, start - v * length], egui::Stroke::new(1.5, color));
    }
    paint::glow(&p, c, radius * 0.87, CYAN.gamma_multiply(0.21));
    brand.symbol.paint(
        &p,
        Rect::from_center_size(c, Vec2::splat(radius * 1.24)),
        Color32::WHITE,
    );
    let text_y = c.y + radius * 1.28;
    p.text(
        egui::pos2(c.x, text_y),
        Align2::CENTER_TOP,
        "Scrigno",
        FontId::new(38.0, bold()),
        Color32::WHITE,
    );
    p.text(
        egui::pos2(c.x, text_y + 57.0),
        Align2::CENTER_TOP,
        t!(
            "Your passwords, encrypted on this device.",
            "Le tue password, cifrate su questo dispositivo."
        ),
        FontId::proportional(15.0),
        Color32::from_white_alpha(225),
    );
    let foot = rect.center_bottom() - Vec2::new(0.0, 38.0);
    let galley = p.layout_no_wrap(
        t!(
            "Local vault   ·   No cloud sync",
            "Archivio locale   ·   Nessuna sincronizzazione cloud"
        )
        .into(),
        FontId::proportional(13.0),
        Color32::from_white_alpha(215),
    );
    Icon::CloudOff.paint(&p, foot - Vec2::new(galley.size().x / 2.0 + 6.0, 0.0), 18.0, CYAN);
    p.galley(
        foot - galley.size() / 2.0 + Vec2::new(10.0, 0.0),
        galley,
        Color32::WHITE,
    );
}

impl App {
    /// The whole-window frame around a form of `width` points.
    fn centered_card(ui: &mut egui::Ui, brand: &Brand, width: f32, add: impl FnOnce(&mut egui::Ui)) {
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let rect = ui.max_rect();
            paint::backdrop(ui.painter(), rect);
            let panel_w = if rect.width() < 910.0 {
                0.0
            } else {
                (rect.width() * 0.40).clamp(364.0, 540.0)
            };
            if panel_w > 0.0 {
                brand_panel(
                    ui,
                    Rect::from_min_size(rect.min, Vec2::new(panel_w, rect.height())),
                    brand,
                );
            }
            let form = Rect::from_min_max(egui::pos2(rect.left() + panel_w, rect.top()), rect.max);
            let mut inner = ui.new_child(
                UiBuilder::new()
                    .max_rect(form.shrink2(Vec2::new(24.0, 0.0)))
                    .layout(Layout::top_down(Align::Center)),
            );
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut inner, |ui| {
                    ui.vertical_centered(|ui| {
                        let height_id = ui.scope_id().with(("form-height", width as u32));
                        let height = ui.data(|d| d.get_temp::<f32>(height_id)).unwrap_or(540.0);
                        ui.add_space(((form.height() - height) / 2.0).max(18.0));
                        let padding = if form.height() < 680.0 {
                            Margin::symmetric(26, 19)
                        } else {
                            Margin::same(32)
                        };
                        let card = card_frame().inner_margin(padding).show(ui, |ui| {
                            if form.height() < 680.0 {
                                ui.spacing_mut().item_spacing.y = 6.0;
                            }
                            ui.set_width(width.min(ui.available_width()));
                            ui.with_layout(Layout::top_down(Align::Min), add);
                        });
                        ui.data_mut(|d| d.insert_temp(height_id, card.response.rect.height()));
                        ui.add_space(18.0);
                    });
                });
        });
    }

    /// The language picker at the foot of a form shown before unlocking: a person can switch before anything else.
    fn language_footer(ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut lang = crate::i18n::lang();
                language_combo(ui, &mut lang);
                if lang != crate::i18n::lang() {
                    crate::ui::appearance::set_language(lang);
                }
            });
        });
    }

    /// The symbol, centred, at the head of a form.
    fn logo(ui: &mut egui::Ui, brand: &Brand) {
        brand.symbol_small.show(ui, brand.symbol_small.size);
    }
}
