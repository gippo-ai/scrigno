//! Surfaces: the solid card, the translucent "glass" card, and the floating panel; plus the category tile.

use crate::generator::Strength;
use crate::ui::icons::Icon;
use crate::ui::paint::{self, HERO, Stop};
use crate::ui::theme::{CYAN, HERO_SHADOW, avatar_color, category_tint, pal, semibold, strength_color};
use crate::vault::Category;
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Sense, Shadow, Stroke, Vec2};

/// Radius of a card inside a page; panels and the hero tiles are rounder.
pub(in crate::ui) const CARD_RADIUS: u8 = 16;
pub(in crate::ui) const PANEL_RADIUS: u8 = 20;

fn soft_shadow(blur: u8, dy: i8, strength: f32) -> Shadow {
    Shadow {
        offset: [0, dy],
        blur,
        spread: 0,
        color: pal().shadow.gamma_multiply(strength),
    }
}

/// A solid card with a hairline edge: the container of one group of settings or facts.
pub(in crate::ui) fn card_frame() -> Frame {
    Frame::new()
        .fill(pal().panel)
        .stroke(Stroke::new(1.0, pal().line))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .shadow(soft_shadow(24, 6, 0.5))
        .inner_margin(Margin::same(18))
}

/// A translucent card over the backdrop (the style of the reference): a light fill, a hairline edge, a soft shadow.
pub(in crate::ui) fn glass_frame() -> Frame {
    Frame::new()
        .fill(pal().glass)
        .stroke(Stroke::new(1.0, pal().glass_edge))
        .corner_radius(CornerRadius::same(PANEL_RADIUS))
        .shadow(soft_shadow(40, 14, 1.0))
        .inner_margin(Margin::same(20))
}

/// A quiet tinted group for rows of facts inside a panel: no edge and no shadow, so a card never sits inside a card.
pub(in crate::ui) fn group_frame() -> Frame {
    Frame::new()
        .fill(pal().raised)
        .corner_radius(CornerRadius::same(CARD_RADIUS - 2))
        .inner_margin(Margin::symmetric(0, 4))
}

/// A floating panel (the item list, the detail pane): solid, round, lifted off the backdrop.
pub(in crate::ui) fn panel_frame() -> Frame {
    Frame::new()
        .fill(pal().panel)
        .stroke(Stroke::new(1.0, pal().line))
        .corner_radius(CornerRadius::same(PANEL_RADIUS))
        .shadow(soft_shadow(40, 14, 1.0))
}

/// Rounded square for an item: a lettered tile for logins and passwords (its colour comes from the title), a tinted
/// tile with the category icon for everything else.
pub(in crate::ui) fn paint_icon(p: &egui::Painter, rect: egui::Rect, cat: Category, title: &str) {
    let size = rect.width();
    let radius = size * 0.3;
    if cat.has_password() {
        let base = avatar_color(title);
        paint::gradient_rrect(
            p,
            rect,
            radius,
            135.0,
            &[Stop(0.0, base.lerp_to_gamma(Color32::WHITE, 0.22)), Stop(1.0, base)],
        );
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
            Color32::WHITE,
        );
    } else {
        paint_category_tile(p, rect, cat);
    }
}

/// A tile tinted with the category's colour, and its icon in the brand gradient.
pub(in crate::ui) fn paint_category_tile(p: &egui::Painter, rect: egui::Rect, cat: Category) {
    let size = rect.width();
    p.rect_filled(rect, size * 0.3, category_tint(cat, pal().dark));
    Icon::of(cat).art(p, rect.center(), size * 0.5, false);
}

pub(in crate::ui) fn item_icon(ui: &mut egui::Ui, cat: Category, title: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect, cat, title);
}

/// A thin bar showing how strong a password is, coloured by how strong.
pub(in crate::ui) fn strength_bar(ui: &mut egui::Ui, strength: Strength, pct: u32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), pal().line);
    let mut fill = rect;
    fill.set_width(rect.width() * (pct as f32 / 100.0).max(0.04));
    p.rect_filled(fill, CornerRadius::same(3), strength_color(strength));
}

/// The deep brand tile behind the item count (Home) and the score (Security): a blue shadow, the hero gradient, a cyan
/// glow at the top edge and, when given, the symbol as a faint watermark centred on `watermark.1`.
pub(in crate::ui) fn paint_hero_tile(
    p: &egui::Painter,
    rect: egui::Rect,
    watermark: Option<(egui::TextureId, egui::Rect, u8)>,
) {
    p.add(
        Shadow {
            offset: [0, 18],
            blur: 36,
            spread: 0,
            color: HERO_SHADOW,
        }
        .as_shape(rect, PANEL_RADIUS),
    );
    paint::gradient_rrect(p, rect, f32::from(PANEL_RADIUS), 125.0, &HERO);
    let clipped = p.with_clip_rect(rect);
    paint::glow(
        &clipped,
        rect.left_top() + Vec2::new(0.35 * rect.width(), 6.0),
        (0.3 * rect.width()).min(170.0),
        CYAN.gamma_multiply(0.28),
    );
    if let Some((texture, at, alpha)) = watermark {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        clipped.image(texture, at, uv, Color32::from_white_alpha(alpha));
    }
}
