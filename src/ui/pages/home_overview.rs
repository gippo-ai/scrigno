//! The tile at the head of Home: how the vault stands. One frosted card with the score on its ringed chip in a well,
//! the problems named beside it and, where there is room, what the vault holds. The entire tile is one keyboard stop
//! and leads to the Security page, where each problem is fixed.
use super::home_facts::{Facts, plural};
use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::state::Nav;
use crate::ui::theme::{accent_text, ink, medium, muted, pal, semibold};
use crate::ui::widgets::{
    CARD_RADIUS, ROW_RADIUS, Tone, focus_color, paint_card, paint_score_ring, paint_well, pill, score_tone,
};
use eframe::egui::{self, Align2, FontId, Painter, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};

const RADIUS: f32 = CARD_RADIUS as f32;
/// Room between a tile's edge and the well inside it.
const INSET: f32 = 12.0;

/// The whole tile as one button, drawn as a frosted card that lifts under the pointer.
fn tile(ui: &egui::Ui, rect: Rect, key: &str, name: &str) -> egui::Response {
    let r = ui.interact(rect, ui.scope_id().with(key), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    paint_card(ui.painter(), rect, RADIUS, r.hovered());
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn feedback(p: &Painter, r: &egui::Response) {
    if r.is_pointer_button_down_on() {
        p.rect_filled(r.rect, RADIUS, pal().accent_soft);
    }
    if r.has_focus() {
        p.rect_stroke(r.rect, RADIUS, Stroke::new(2.0, focus_color()), StrokeKind::Inside);
    }
}

/// The words that say where a tile leads, with an arrow: the last line of the tile.
fn way_in(p: &Painter, at: egui::Pos2, text: &str, room: f32) {
    let w = paint::text_clipped(
        p,
        at,
        Align2::LEFT_CENTER,
        text,
        FontId::new(14.0, semibold()),
        accent_text(),
        room - 24.0,
    );
    Icon::ArrowRight.paint(p, at + vec2(w + 14.0, 0.0), 16.0, accent_text());
}

/// Window of the tile under which the vault's facts no longer fit beside the problems.
const FACTS_FROM: f32 = 740.0;
const FACTS_W: f32 = 250.0;

/// What the vault holds, as three quiet lines at the end of the tile.
fn holdings(p: &Painter, rect: Rect, f: &Facts) {
    let x = rect.right() - FACTS_W;
    p.vline(x, rect.y_range().shrink(22.0), Stroke::new(1.0, pal().line));
    let lines = [
        (
            Icon::Layers,
            plural(f.total, t!("item", "elemento"), t!("items", "elementi")),
        ),
        (
            Icon::Archive,
            plural(f.vaults, t!("vault", "archivio"), t!("vaults", "archivi")),
        ),
        (
            Icon::CloudOff,
            t!("Encrypted on this device", "Cifrati su questo dispositivo").to_string(),
        ),
    ];
    let step = 28.0;
    let top = rect.center().y - step;
    for (i, (icon, text)) in lines.iter().enumerate() {
        let at = pos2(x + 30.0, top + step * i as f32);
        icon.paint(p, at, 16.0, muted());
        paint::text_clipped(
            p,
            at + vec2(18.0, 0.0),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(13.5),
            muted(),
            FACTS_W - 66.0,
        );
    }
}

/// The problems by name, each on its own amber chip, as many as fit before `limit`.
fn problems(p: &Painter, at: egui::Pos2, limit: f32, f: &Facts) {
    if f.problems.is_empty() {
        Icon::CircleCheck.paint(p, at + vec2(8.0, 13.0), 16.0, pal().ok);
        paint::text_clipped(
            p,
            at + vec2(24.0, 13.0),
            Align2::LEFT_CENTER,
            t!("No problems found", "Nessun problema rilevato"),
            FontId::proportional(14.0),
            muted(),
            limit - at.x - 24.0,
        );
        return;
    }
    let (fg, bg) = Tone::Warn.colors();
    let mut x = at.x;
    for (i, (title, n)) in f.problems.iter().enumerate() {
        let galley = p.layout_no_wrap(format!("{title} · {n}"), FontId::new(13.0, medium()), fg);
        let chip = Rect::from_min_size(pos2(x, at.y), galley.size() + vec2(24.0, 10.0));
        if chip.right() > limit {
            if i == 0 {
                // not even one fits: say it as plain words, cut where the room ends
                let text = format!("{title} · {n}");
                let font = FontId::new(13.0, medium());
                paint::text_clipped(
                    p,
                    at + vec2(0.0, 13.0),
                    Align2::LEFT_CENTER,
                    &text,
                    font,
                    fg,
                    limit - at.x,
                );
            }
            break;
        }
        p.rect_filled(chip, chip.height() / 2.0, bg);
        p.galley(chip.min + vec2(12.0, 5.0), galley, fg);
        x = chip.right() + 8.0;
    }
}

fn standing(ui: &mut egui::Ui, rect: Rect, f: &Facts) -> bool {
    let title = t!("Security", "Sicurezza");
    let action = if f.flagged == 0 {
        t!("View report", "Vedi rapporto").to_string()
    } else {
        let n = plural(f.flagged, t!("item", "elemento"), t!("items", "elementi"));
        tf!("Review {n}", "Controlla {n}")
    };
    let score = f.score.unwrap_or_default();
    let response = tile(ui, rect, "security-summary", &format!("{title}, {score}/100. {action}"));
    let p = ui.painter().with_clip_rect(rect);
    let side = rect.height() - 2.0 * INSET;
    let well = Rect::from_min_size(rect.min + Vec2::splat(INSET), Vec2::splat(side));
    let diameter = side * 0.58;
    paint_well(&p, well, ROW_RADIUS, well.center(), diameter / 2.0);
    paint_score_ring(&p, well.center(), diameter, score);
    let with_facts = rect.width() >= FACTS_FROM;
    if with_facts {
        holdings(&p, rect, f);
    }
    let x = well.right() + 22.0;
    let right = rect.right() - if with_facts { FACTS_W + 20.0 } else { 18.0 };
    let y = rect.top();
    let heading = p.text(
        pos2(x, y + 32.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(17.0, semibold()),
        ink(),
    );
    let st = crate::watchtower::score_strength(score);
    let mut tag = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(
        pos2(heading.right() + 10.0, y + 20.0),
        pos2(right, y + 45.0),
    )));
    pill(&mut tag, score_tone(score), st.label());
    problems(&p, pos2(x, y + 56.0), right, f);
    way_in(&p, pos2(x, rect.bottom() - 28.0), &action, right - x);
    feedback(&p, &response);
    response.clicked()
}

pub(super) fn overview(ui: &mut egui::Ui, f: &Facts) -> Option<Nav> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 144.0), Sense::hover());
    standing(ui, rect, f).then_some(Nav::Watchtower)
}
