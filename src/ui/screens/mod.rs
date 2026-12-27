//! Whole-window screens. Lock, create account, emergency kit and "already open" share one frame: the brand well on
//! the left (rings around the symbol on its raised chip), and the form in a frosted card on the right.

mod busy;
mod create;
mod emergency_kit;
mod lock;
mod main;
mod newer_vault;

pub(in crate::ui) use emergency_kit::{export_dir, save_kit};

use crate::ui::App;
use crate::ui::brand::Brand;
use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::theme::{accent_text, bold, ink, muted, pal};
use crate::ui::widgets::{PANEL_RADIUS, card_frame, language_combo, paint_chip, paint_well};
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Margin, Rect, UiBuilder, Vec2};

/// Room between the window's edge and the brand well.
const WELL_INSET: f32 = 16.0;

/// The brand side of the frame: one large well with its rings, the symbol on the raised chip, the name and what the
/// program is in one line. Keep the form clear of decoration.
fn brand_panel(ui: &mut egui::Ui, rect: Rect, brand: &Brand) {
    let well = Rect::from_min_max(
        rect.min + Vec2::splat(WELL_INSET),
        rect.max - Vec2::new(0.0, WELL_INSET),
    );
    let p = ui.painter().with_clip_rect(well);
    let c = well.center() - Vec2::new(0.0, well.height() * 0.105);
    let chip = (well.width() * 0.2).min(well.height() * 0.13).round();
    paint_well(&p, well, PANEL_RADIUS as f32, c, chip);
    paint_chip(&p, c, chip);
    brand
        .symbol
        .paint(&p, Rect::from_center_size(c, Vec2::splat(chip * 1.24)), Color32::WHITE);
    let text_y = c.y + chip + 44.0;
    p.text(
        egui::pos2(c.x, text_y),
        Align2::CENTER_TOP,
        "Scrigno",
        FontId::new(34.0, bold()),
        ink(),
    );
    p.text(
        egui::pos2(c.x, text_y + 52.0),
        Align2::CENTER_TOP,
        t!(
            "Your passwords, encrypted on this device.",
            "Le tue password, cifrate su questo dispositivo."
        ),
        FontId::proportional(15.0),
        muted(),
    );
    let foot = well.center_bottom() - Vec2::new(0.0, 34.0);
    let galley = p.layout_no_wrap(
        t!(
            "Local vault   ·   No cloud sync",
            "Archivio locale   ·   Nessuna sincronizzazione cloud"
        )
        .into(),
        FontId::proportional(13.0),
        muted(),
    );
    let pill = Rect::from_center_size(foot, galley.size() + Vec2::new(58.0, 18.0));
    paint::drop_shadow(&p, pill, pill.height() / 2.0, 3, 10, pal().shadow.gamma_multiply(0.7));
    p.rect_filled(pill, pill.height() / 2.0, pal().raised);
    Icon::CloudOff.paint(
        &p,
        foot - Vec2::new(galley.size().x / 2.0 + 6.0, 0.0),
        17.0,
        accent_text(),
    );
    p.galley(foot - galley.size() / 2.0 + Vec2::new(10.0, 0.0), galley, muted());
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
