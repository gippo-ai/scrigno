//! Drawing egui has no call for: gradients, soft glows and the progress ring.
//!
//! egui has no gradient fill and no backdrop blur. Gradients here are meshes whose vertices carry the colour (the
//! GPU interpolates them); a rounded shape is cut into slabs between the gradient's stops so the colour is exactly
//! linear inside each one. "Glass" is not blur: it is a translucent fill, a hairline edge and a soft shadow, laid
//! over the window backdrop (see `backdrop`).

use super::theme::{ACTION_FROM, CYAN, ELECTRIC, VIOLET, pal};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{self, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};

/// A colour stop of a gradient: position 0..=1 along the gradient line, and the colour there.
#[derive(Clone, Copy)]
pub(super) struct Stop(pub f32, pub Color32);

/// Brand gradient (cyan → electric → violet).
pub(super) const BRAND: [Stop; 3] = [Stop(0.0, CYAN), Stop(0.48, ELECTRIC), Stop(1.0, VIOLET)];
/// The main action: a violet surface with white labels, including on hover. It leans to the brand's electric at one
/// end, so the brand's "electric to violet" is still in it.
pub(super) const CTA: [Stop; 2] = [Stop(0.0, ACTION_FROM), Stop(1.0, VIOLET)];

/// The outline of a rounded rectangle, clockwise from the top-left corner's start.
fn rrect_outline(rect: Rect, radius: f32, seg: usize) -> Vec<Pos2> {
    let r = radius.clamp(0.0, rect.width().min(rect.height()) / 2.0);
    if r < 0.5 {
        return vec![
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
    }
    let corners = [
        (Pos2::new(rect.min.x + r, rect.min.y + r), PI),
        (Pos2::new(rect.max.x - r, rect.min.y + r), 1.5 * PI),
        (Pos2::new(rect.max.x - r, rect.max.y - r), 0.0),
        (Pos2::new(rect.min.x + r, rect.max.y - r), 0.5 * PI),
    ];
    let mut out = Vec::with_capacity(4 * (seg + 1));
    for (c, start) in corners {
        for i in 0..=seg {
            let a = start + (PI / 2.0) * i as f32 / seg as f32;
            out.push(c + Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    out
}

/// Keeps the part of a convex polygon where `dot(p, dir) >= c` (or `<= c`).
fn clip(poly: &[Pos2], dir: Vec2, c: f32, keep_ge: bool) -> Vec<Pos2> {
    let side = |p: Pos2| {
        let d = p.to_vec2().dot(dir) - c;
        if keep_ge { d } else { -d }
    };
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (da, db) = (side(a), side(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(a + (b - a) * (da / (da - db)));
        }
    }
    out
}

/// The colour of a gradient at `t`.
pub(super) fn color_at(stops: &[Stop], t: f32) -> Color32 {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return Color32::TRANSPARENT;
    };
    if t <= first.0 {
        return first.1;
    }
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let k = ((t - w[0].0) / (w[1].0 - w[0].0).max(1e-6)).clamp(0.0, 1.0);
            return w[0].1.lerp_to_gamma(w[1].1, k);
        }
    }
    last.1
}

/// Fills a rounded rectangle with a linear gradient. `angle_deg` is the CSS angle (90 = left to right, 180 = top to
/// bottom, 135 = towards the bottom-right corner).
pub(super) fn gradient_rrect(p: &Painter, rect: Rect, radius: f32, angle_deg: f32, stops: &[Stop]) {
    if stops.len() < 2 || rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let a = angle_deg.to_radians();
    let u = Vec2::new(a.sin(), -a.cos());
    let len = rect.width() * u.x.abs() + rect.height() * u.y.abs();
    let origin = rect.center().to_vec2().dot(u);
    let at = |t: f32| (t - 0.5) * len + origin;
    let t_of = |pt: Pos2| (pt.to_vec2().dot(u) - origin) / len + 0.5;
    let outline = rrect_outline(rect, radius, 10);
    let last = stops.len() - 2;
    for (i, w) in stops.windows(2).enumerate() {
        let mut poly = outline.clone();
        if i > 0 {
            poly = clip(&poly, u, at(w[0].0), true);
        }
        if i < last {
            poly = clip(&poly, u, at(w[1].0), false);
        }
        if poly.len() < 3 {
            continue;
        }
        let mut mesh = Mesh::default();
        for pt in &poly {
            let t = t_of(*pt).clamp(w[0].0, w[1].0);
            let k = (t - w[0].0) / (w[1].0 - w[0].0).max(1e-6);
            mesh.colored_vertex(*pt, w[0].1.lerp_to_gamma(w[1].1, k));
        }
        for k in 1..poly.len() as u32 - 1 {
            mesh.add_triangle(0, k, k + 1);
        }
        p.add(Shape::mesh(mesh));
    }
}

/// A soft round glow: `color` at the centre fading to nothing at `radius`.
pub(super) fn glow(p: &Painter, center: Pos2, radius: f32, color: Color32) {
    const N: usize = 48;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for (r, k) in [(0.5, 0.38), (1.0, 0.0)] {
        for i in 0..N {
            let a = TAU * i as f32 / N as f32;
            mesh.colored_vertex(
                center + Vec2::new(a.cos(), a.sin()) * radius * r,
                color.gamma_multiply(k),
            );
        }
    }
    let n = N as u32;
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.add_triangle(0, 1 + i, 1 + j);
        mesh.add_triangle(1 + i, 1 + n + i, 1 + n + j);
        mesh.add_triangle(1 + i, 1 + n + j, 1 + j);
    }
    p.add(Shape::mesh(mesh));
}

/// A progress ring: a track, and an arc from the top clockwise covering `frac` (0..=1), coloured along `stops`.
pub(super) fn ring(p: &Painter, center: Pos2, radius: f32, width: f32, frac: f32, track: Color32, stops: &[Stop]) {
    p.circle_stroke(center, radius, Stroke::new(width, track));
    let frac = frac.clamp(0.0, 1.0);
    if frac <= 0.0 {
        return;
    }
    let n = ((frac * 120.0).ceil() as usize).max(6);
    let mut mesh = Mesh::default();
    let at = |i: usize| {
        let t = i as f32 / n as f32;
        let a = -PI / 2.0 + TAU * frac * t;
        (Vec2::new(a.cos(), a.sin()), color_at(stops, t))
    };
    for i in 0..=n {
        let (d, c) = at(i);
        mesh.colored_vertex(center + d * (radius - width / 2.0), c);
        mesh.colored_vertex(center + d * (radius + width / 2.0), c);
    }
    for i in 0..n as u32 {
        let k = 2 * i;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    p.add(Shape::mesh(mesh));
    // round ends
    for i in [0, n] {
        let (d, c) = at(i);
        p.circle_filled(center + d * radius, width / 2.0, c);
    }
}

/// Fades the lower edge of a scroll area that has more below, so a cut row reads as "more below". The area is on a
/// frosted card: the fade ends in the card's own colour there (its translucent fill over the ground behind it).
pub(super) fn scroll_fade<R>(ui: &egui::Ui, out: &egui::containers::scroll_area::ScrollAreaOutput<R>) {
    let more = out.content_size.y - out.state.clamped_offset().y > out.inner_rect.height() + 1.0;
    if !more {
        return;
    }
    let edge = out.inner_rect;
    let band = Rect::from_min_max(Pos2::new(edge.left(), edge.bottom() - 34.0), edge.right_bottom());
    let color = ground_at(ui.ctx().content_rect(), band.center_bottom()).blend(pal().glass);
    let stops = [Stop(0.0, color.gamma_multiply(0.0)), Stop(1.0, color)];
    gradient_rrect(ui.painter(), band, 0.0, 180.0, &stops);
}

/// Text on one line, cut with an ellipsis where it would pass `max_width`. `anchor` says which point of the text `pos`
/// is. Returns the width the text took.
pub(super) fn text_clipped(
    p: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> f32 {
    let mut job = LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = TextWrapping {
        max_width: max_width.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = p.layout_job(job);
    let top_left = anchor.anchor_size(pos, galley.size()).min;
    let w = galley.size().x;
    p.galley(top_left, galley, color);
    w
}

/// Direction of the ground's wash (a CSS angle).
const GROUND_ANGLE: f32 = 160.0;

/// The colour of the ground's wash at `at`, for a fade that must end in what is really behind it. `window` is the
/// rectangle [`backdrop`] was painted on. The glows are left out: they are faint where fades are (the lower left).
pub(super) fn ground_at(window: Rect, at: Pos2) -> Color32 {
    let pal = pal();
    let a = GROUND_ANGLE.to_radians();
    let u = Vec2::new(a.sin(), -a.cos());
    let len = window.width() * u.x.abs() + window.height() * u.y.abs();
    let t = (at - window.center()).dot(u) / len.max(1.0) + 0.5;
    color_at(&[Stop(0.0, pal.bg_top), Stop(1.0, pal.bg_bottom)], t)
}

/// The window ground: a quiet warm-grey wash, lit from the top-left.
pub(super) fn backdrop(p: &Painter, rect: Rect) {
    let pal = pal();
    gradient_rrect(
        p,
        rect,
        0.0,
        GROUND_ANGLE,
        &[Stop(0.0, pal.bg_top), Stop(1.0, pal.bg_bottom)],
    );
    let r = rect.width().max(rect.height());
    let clip = p.with_clip_rect(rect);
    let light = if pal.dark { 0x08 } else { 0x5a };
    glow(
        &clip,
        rect.left_top() + Vec2::new(0.18 * r, 0.0),
        0.6 * r,
        Color32::from_white_alpha(light),
    );
    // the brand's violet breathes in the dark ground only: on the light one colour arrives with the action
    if pal.dark {
        let tint = Color32::from_rgba_unmultiplied(VIOLET.r(), VIOLET.g(), VIOLET.b(), 0x12);
        glow(&clip, rect.right_bottom() - Vec2::new(0.08 * r, 0.0), 0.6 * r, tint);
    }
}

/// A soft dropped shadow under a rounded rectangle: `dy` points down, blurred over `blur`.
pub(super) fn drop_shadow(p: &Painter, rect: Rect, radius: f32, dy: i8, blur: u8, color: Color32) {
    let shadow = egui::Shadow {
        offset: [0, dy],
        blur,
        spread: 0,
        color,
    };
    p.add(shadow.as_shape(rect, radius));
}

/// Concentric circles around `center`, `step` apart from `first` outward, each fainter than the one inside it: the
/// pattern of a well. Nothing is drawn past `reach`.
pub(super) fn rings(p: &Painter, center: Pos2, first: f32, step: f32, reach: f32, color: Color32) {
    let count = (((reach - first) / step).floor() as i32 + 1).clamp(0, 12);
    for n in 0..count {
        let fade = 1.0 - n as f32 / (count as f32 + 1.0);
        p.circle_stroke(
            center,
            first + step * n as f32,
            egui::Stroke::new(1.0, color.gamma_multiply(fade)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gradient_reads_its_stops_and_clamps_outside_them() {
        let s = [
            Stop(0.0, Color32::BLACK),
            Stop(0.5, Color32::WHITE),
            Stop(1.0, Color32::BLACK),
        ];
        assert_eq!(color_at(&s, -1.0), Color32::BLACK);
        assert_eq!(color_at(&s, 0.5), Color32::WHITE);
        assert_eq!(color_at(&s, 2.0), Color32::BLACK);
        assert_eq!(color_at(&[], 0.5), Color32::TRANSPARENT);
    }

    #[test]
    fn clipping_a_square_in_half_keeps_half_the_area() {
        let sq = [
            Pos2::new(0.0, 0.0),
            Pos2::new(2.0, 0.0),
            Pos2::new(2.0, 2.0),
            Pos2::new(0.0, 2.0),
        ];
        let half = clip(&sq, Vec2::new(1.0, 0.0), 1.0, true);
        let area = |p: &[Pos2]| {
            (0..p.len())
                .map(|i| {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    a.x * b.y - b.x * a.y
                })
                .sum::<f32>()
                .abs()
                / 2.0
        };
        assert!((area(&half) - 2.0).abs() < 1e-4, "got {}", area(&half));
    }

    #[test]
    fn a_rounded_outline_stays_inside_its_rectangle() {
        let r = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(100.0, 50.0));
        for pt in rrect_outline(r, 40.0, 10) {
            assert!(r.expand(0.01).contains(pt), "{pt:?}");
        }
    }
}
