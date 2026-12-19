//! The well: a recessed area with concentric rings and one raised round chip that holds an icon, a mark or a figure.
//! It is the app's one recurring picture: the lock screen, the tiles of Home, the empty states, the score and the
//! windows that ask for a decision all use it, so "this is the thing in question" always looks the same.

use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::theme::{pal, tinted};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

/// The recessed area alone, with its rings around `center`, starting just outside a chip of radius `chip`.
pub(in crate::ui) fn paint_well(p: &egui::Painter, rect: Rect, radius: f32, center: Pos2, chip: f32) {
    let pal = pal();
    p.rect_filled(rect, radius, pal.well);
    // rings stop before the rounded corners, so none pokes out of the well
    let corner = rect
        .left_top()
        .distance(center)
        .min(rect.right_top().distance(center))
        .min(rect.left_bottom().distance(center))
        .min(rect.right_bottom().distance(center));
    let reach = (corner - radius * 0.45).max(chip);
    let step = (chip * 0.62).clamp(14.0, 44.0);
    paint::rings(&p.with_clip_rect(rect), center, chip + step, step, reach, pal.ring);
}

/// The raised round chip: a white disc with a soft dropped shadow and a hairline rim.
pub(in crate::ui) fn paint_chip(p: &egui::Painter, center: Pos2, radius: f32) {
    let pal = pal();
    let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
    let dy = (radius * 0.28).clamp(2.0, 12.0) as i8;
    let blur = (radius * 0.8).clamp(6.0, 34.0) as u8;
    paint::drop_shadow(p, rect, radius, dy, blur, pal.shadow.gamma_multiply(1.5));
    p.circle(center, radius, pal.raised, Stroke::new(1.0, pal.glass_edge));
}

/// A well with a chip in its middle holding `icon` in the brand gradient.
pub(in crate::ui) fn paint_well_icon(p: &egui::Painter, rect: Rect, radius: f32, chip: f32, icon: Icon) {
    paint_well(p, rect, radius, rect.center(), chip);
    paint_chip(p, rect.center(), chip);
    icon.art(p, rect.center(), chip * 0.92);
}

/// A small round chip tinted with `color`, holding `icon` in that colour: what names a place in the sidebar and a
/// kind of thing in a header.
pub(in crate::ui) fn paint_tinted_chip(p: &egui::Painter, center: Pos2, radius: f32, icon: Icon, color: Color32) {
    let (fill, ink) = tinted(color);
    p.circle_filled(center, radius, fill);
    icon.paint(p, center, radius * 1.12, ink);
}
