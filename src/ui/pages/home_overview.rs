//! Vault summary and security review. Each entire panel is one keyboard stop.
use super::home_facts::{Facts, plural};
use crate::ui::brand::Picture;
use crate::ui::icons::Icon;
use crate::ui::paint::{self, Stop};
use crate::ui::state::Nav;
use crate::ui::theme::{CYAN, accent_text, bold, ink, medium, muted, pal, rgb, semibold};
use crate::ui::widgets::{PANEL_RADIUS, focus_color, paint_hero_tile, paint_score_ring, pill, score_tone};
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::f32::consts::TAU;

/// The lock screen's combination dial, drawn at the current display scale.
fn dial(p: &Painter, center: Pos2, r: f32, symbol: &Picture) {
    let light = Color32::from_white_alpha;
    let face = |radius: f32, top, bottom| {
        let rect = Rect::from_center_size(center, Vec2::splat(2.0 * radius));
        paint::gradient_rrect(p, rect, radius, 148.0, &[Stop(0.0, top), Stop(1.0, bottom)]);
    };
    paint::glow(p, center, r * 1.95, CYAN.gamma_multiply(0.22));
    for n in 1..=4 {
        p.circle_stroke(center, r * (1.0 + 0.18 * n as f32), Stroke::new(1.0, light(42 - 8 * n)));
    }
    p.circle_filled(center + vec2(0.0, 5.0), r, rgb([18, 48, 135]));
    face(r, rgb([131, 231, 255]), rgb([39, 103, 230]));
    face(r - 2.0, rgb([44, 118, 230]), rgb([13, 39, 113]));
    p.circle_stroke(center, r * 0.93, Stroke::new(1.0, light(75)));
    for i in 0..60 {
        let dir = Vec2::angled(TAU * (i as f32 / 60.0 - 0.25));
        let major = i % 5 == 0;
        let (inner, width, color) = if major {
            (0.76, 1.8, light(235))
        } else {
            (0.83, 1.0, light(130))
        };
        p.line_segment(
            [center + dir * r * inner, center + dir * r * 0.89],
            Stroke::new(width, color),
        );
    }
    face(r * 0.70, rgb([6, 36, 101]), rgb([86, 173, 255]));
    face(r * 0.66, rgb([28, 79, 177]), rgb([9, 23, 71]));
    p.circle_stroke(center, r * 0.62, Stroke::new(1.0, light(55)));
    symbol.paint(p, Rect::from_center_size(center, Vec2::splat(r * 1.04)), Color32::WHITE);
}

fn panel_action(ui: &egui::Ui, rect: Rect, key: &str, name: &str) -> egui::Response {
    let r = ui.interact(rect, ui.scope_id().with(key), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn feedback(p: &Painter, r: &egui::Response, blue: bool) {
    if r.is_pointer_button_down_on() {
        p.rect_filled(r.rect, PANEL_RADIUS, Color32::from_black_alpha(20));
    } else if r.hovered() {
        p.rect_stroke(
            r.rect,
            PANEL_RADIUS,
            Stroke::new(1.5, if blue { CYAN } else { pal().accent_text }),
            StrokeKind::Inside,
        );
    }
    if r.has_focus() {
        p.rect_stroke(
            r.rect.shrink(3.0),
            PANEL_RADIUS - 2,
            Stroke::new(2.0, if blue { CYAN } else { focus_color() }),
            StrokeKind::Inside,
        );
    }
}

fn totals(ui: &egui::Ui, rect: Rect, f: &Facts, symbol: &Picture) -> bool {
    let label = t!("All items", "Tutti gli elementi");
    let summary = format!(
        "{}   ·   {}",
        plural(f.vaults, t!("vault", "archivio"), t!("vaults", "archivi")),
        plural(f.favs, t!("favorite", "preferito"), t!("favorites", "preferiti"))
    );
    let response = panel_action(ui, rect, "vault-total", &format!("{label}, {}, {summary}", f.total));
    paint_hero_tile(ui.painter(), rect, None);
    let p = ui.painter().with_clip_rect(rect);
    let r = (rect.width() * 0.16).min(65.0);
    let c = pos2(rect.right() - r - 24.0, rect.center().y - 3.0);
    let x = rect.left() + 23.0;
    let width = c.x - r - x - 6.0;
    let font = FontId::new(13.0, medium());
    let summary_w = p.layout_no_wrap(summary.clone(), font.clone(), Color32::WHITE).size().x;
    if width > summary_w && width > 142.0 {
        dial(&p, c, r, symbol);
    }
    p.text(
        pos2(x, rect.top() + 32.0),
        Align2::LEFT_CENTER,
        label,
        FontId::new(16.0, semibold()),
        Color32::WHITE,
    );
    let count = f.total.to_string();
    let size = if count.len() > 5 { 32.0 } else { 48.0 };
    paint::text_clipped(
        &p,
        pos2(x, rect.center().y - 1.0),
        Align2::LEFT_CENTER,
        &count,
        FontId::new(size, bold()),
        Color32::WHITE,
        width.max(132.0),
    );
    paint::text_clipped(
        &p,
        pos2(x, rect.bottom() - 29.0),
        Align2::LEFT_CENTER,
        &summary,
        font,
        Color32::WHITE,
        rect.width() - 42.0,
    );
    feedback(&p, &response, true);
    response.clicked()
}

fn review(ui: &mut egui::Ui, rect: Rect, f: &Facts) -> bool {
    let title = t!("Security score", "Punteggio sicurezza");
    let action = if f.flagged == 0 {
        t!("View report", "Vedi rapporto").to_string()
    } else {
        let n = plural(f.flagged, t!("item", "elemento"), t!("items", "elementi"));
        tf!("Review {n}", "Controlla {n}")
    };
    let score = f.score.unwrap_or_default();
    let response = panel_action(ui, rect, "security-summary", &format!("{title}, {score}/100. {action}"));
    let p = ui.painter();
    p.rect(
        rect,
        PANEL_RADIUS,
        pal().panel,
        Stroke::new(1.0, pal().line),
        StrokeKind::Inside,
    );
    let diameter = (rect.width() * 0.225).clamp(72.0, 108.0);
    let c = pos2(rect.left() + 22.0 + diameter / 2.0, rect.center().y);
    paint_score_ring(p, c, diameter, score, false, pal().line, ink());
    let x = rect.left() + diameter + 44.0;
    let right = rect.right() - 18.0;
    let w = right - x;
    let y = rect.top();
    let label = if w < 248.0 { t!("Security", "Sicurezza") } else { title };
    let heading = p.text(
        pos2(x, y + 31.0),
        Align2::LEFT_CENTER,
        label,
        FontId::new(16.0, semibold()),
        ink(),
    );
    let st = crate::watchtower::score_strength(score);
    let mut tag = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(
        pos2(heading.right() + 10.0, y + 19.0),
        pos2(right, y + 44.0),
    )));
    pill(&mut tag, score_tone(score), st.label());
    let p = ui.painter();
    let issue = |i: usize, text: &str, ok: bool| {
        let at = pos2(x + 8.0, y + 66.0 + 25.0 * i as f32);
        let (icon, color) = if ok {
            (Icon::CircleCheck, pal().ok)
        } else {
            (Icon::CircleAlert, pal().warn)
        };
        icon.paint(p, at, 15.0, color);
        paint::text_clipped(
            p,
            at + vec2(16.0, 0.0),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(14.0),
            muted(),
            w - 24.0,
        );
    };
    if f.problems.is_empty() {
        issue(0, t!("No problems found", "Nessun problema rilevato"), true);
    }
    for (i, (title, n)) in f.problems.iter().take(2).enumerate() {
        issue(i, &format!("{title} · {n}"), false);
    }
    let link = p.text(
        pos2(x, rect.bottom() - 29.0),
        Align2::LEFT_CENTER,
        &action,
        FontId::new(14.0, semibold()),
        accent_text(),
    );
    Icon::ArrowRight.paint(p, link.right_center() + vec2(16.0, 0.0), 16.0, accent_text());
    feedback(p, &response, false);
    response.clicked()
}

pub(super) fn overview(ui: &mut egui::Ui, f: &Facts, symbol: &Picture) -> Option<Nav> {
    let w = ui.available_width();
    let gap = 16.0;
    let stacked = w < 660.0;
    let h = 162.0;
    let (row, _) = ui.allocate_exact_size(vec2(w, if stacked { 2.0 * h + gap } else { h }), Sense::hover());
    let mut left = row;
    let mut right = row;
    if stacked {
        left.set_height(h);
        right.min.y = left.bottom() + gap;
    } else {
        left.set_width(((w - gap) * 0.43).round());
        right.min.x = left.right() + gap;
    }
    let all = totals(ui, left, f, symbol);
    let security = review(ui, right, f);
    if all {
        Some(Nav::All)
    } else if security {
        Some(Nav::Watchtower)
    } else {
        None
    }
}
