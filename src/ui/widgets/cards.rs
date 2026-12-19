//! Surfaces: the frosted card, the white group inside it, the row-card of a list, and the tile of an item.

use crate::generator::Strength;
use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::theme::{avatar_color, category_color, pal, semibold, strength_color, tinted};
use crate::vault::Category;
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Sense, Shadow, Stroke, StrokeKind, Vec2};

/// Radius of a card inside a page; the panels of the main screen and the pop-up windows are rounder.
pub(in crate::ui) const CARD_RADIUS: u8 = 20;
pub(in crate::ui) const PANEL_RADIUS: u8 = 24;
/// Radius of a row-card, of a group of fields and of a well.
pub(in crate::ui) const ROW_RADIUS: f32 = 14.0;

fn soft_shadow(blur: u8, dy: i8, strength: f32) -> Shadow {
    Shadow {
        offset: [0, dy],
        blur,
        spread: 0,
        color: pal().shadow.gamma_multiply(strength),
    }
}

fn frosted(radius: u8) -> Frame {
    Frame::new()
        .fill(pal().glass)
        .stroke(Stroke::new(1.0, pal().glass_edge))
        .corner_radius(CornerRadius::same(radius))
        .shadow(soft_shadow(30, 10, 0.55))
}

/// A frosted card over the ground: the container of one group of settings or facts. A translucent white fill, a
/// bright rim and a soft dropped shadow (egui has no blur: the "frost" is the fill).
pub(in crate::ui) fn card_frame() -> Frame {
    frosted(CARD_RADIUS).inner_margin(Margin::same(20))
}

/// The large frosted panel of the main screen (the detail pane).
pub(in crate::ui) fn panel_frame() -> Frame {
    frosted(PANEL_RADIUS)
}

/// The same card painted at `rect`, for a tile that lays out its own content. `lifted` is its hover state.
pub(in crate::ui) fn paint_card(p: &egui::Painter, rect: egui::Rect, radius: f32, lifted: bool) {
    let strength = if lifted { 0.85 } else { 0.55 };
    paint::drop_shadow(p, rect, radius, 10, 30, pal().shadow.gamma_multiply(strength));
    p.rect(
        rect,
        radius,
        pal().glass,
        Stroke::new(1.0, pal().glass_edge),
        StrokeKind::Inside,
    );
}

/// A white group for rows of facts inside a card: a hairline and no shadow, so it reads as a sheet laid on the card.
pub(in crate::ui) fn group_frame() -> Frame {
    Frame::new()
        .fill(pal().raised)
        .stroke(Stroke::new(1.0, pal().line))
        .corner_radius(CornerRadius::same(ROW_RADIUS as u8))
        .inner_margin(Margin::symmetric(0, 4))
}

/// How a row-card is drawn.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) enum RowState {
    Rest,
    Hovered,
    Selected,
}

/// One item of a list as a white card. At rest it lies flat on the ground; hovered it lifts; the selected one keeps
/// the lift and takes the accent as its edge.
pub(in crate::ui) fn paint_row_card(p: &egui::Painter, rect: egui::Rect, state: RowState) {
    let pal = pal();
    let fill = match state {
        RowState::Rest if pal.dark => pal.raised.gamma_multiply(0.72),
        RowState::Rest => Color32::from_white_alpha(0xd6),
        _ => pal.raised,
    };
    if state != RowState::Rest {
        paint::drop_shadow(p, rect, ROW_RADIUS, 6, 18, pal.shadow.gamma_multiply(0.6));
    }
    let edge = match state {
        RowState::Selected => Stroke::new(1.5, pal.accent),
        _ => Stroke::new(1.0, pal.glass_edge),
    };
    p.rect(rect, ROW_RADIUS, fill, edge, StrokeKind::Inside);
}

/// Rounded square for an item: a lettered tile for logins and passwords (its colour comes from the title), a tinted
/// tile with the category icon for everything else.
pub(in crate::ui) fn paint_icon(p: &egui::Painter, rect: egui::Rect, cat: Category, title: &str) {
    let size = rect.width();
    if cat.has_password() {
        let (fill, ink) = tinted(avatar_color(title));
        p.rect_filled(rect, size * 0.3, fill);
        let letter = title
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into());
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            letter,
            egui::FontId::new(size * 0.44, semibold()),
            ink,
        );
    } else {
        paint_category_tile(p, rect, cat);
    }
}

/// A tile tinted with the category's colour, and its icon in the brand gradient.
pub(in crate::ui) fn paint_category_tile(p: &egui::Painter, rect: egui::Rect, cat: Category) {
    let size = rect.width();
    p.rect_filled(rect, size * 0.3, tinted(category_color(cat)).0);
    Icon::of(cat).art(p, rect.center(), size * 0.5);
}

pub(in crate::ui) fn item_icon(ui: &mut egui::Ui, cat: Category, title: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect, cat, title);
}

/// A thin bar showing how strong a password is, coloured by how strong.
pub(in crate::ui) fn strength_bar(ui: &mut egui::Ui, strength: Strength, pct: u32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), pal().line_strong);
    let mut fill = rect;
    fill.set_width(rect.width() * (pct as f32 / 100.0).max(0.04));
    p.rect_filled(fill, CornerRadius::same(3), strength_color(strength));
}
