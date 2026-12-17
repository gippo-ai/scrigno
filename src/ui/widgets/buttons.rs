//! Buttons and small status labels. Every control here draws its own states (rest, hover, pressed, keyboard focus,
//! disabled) and reports itself to the accessibility tree, so none of them is a bare painted rectangle.

use crate::ui::icons::Icon;
use crate::ui::paint::{self, CTA};
use crate::ui::theme::{ATTENTION, CYAN, DANGER_FILL, accent_text, danger, good, ink, muted, pal, semibold, warn};
use eframe::egui::{self, Color32, CursorIcon, FontId, Response, Sense, Stroke, StrokeKind, Vec2};

const RADIUS: f32 = 9.0;
const ICON: f32 = 16.0;
const GAP: f32 = 8.0;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Brand gradient, white text: the one main action of a view.
    Primary,
    /// Red, white text: a destructive action.
    Danger,
    /// Quiet surface with a hairline: every other action.
    Tonal,
}

fn label_info(resp: &Response, enabled: bool, text: &str) {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
}

/// Draws a button: optional icon, then text. Returns the response (click, hover, focus).
fn draw(ui: &mut egui::Ui, kind: Kind, icon: Option<Icon>, label: &str, full: bool) -> Response {
    let enabled = ui.is_enabled();
    let on_fill = kind != Kind::Tonal && enabled;
    let fg = if on_fill {
        Color32::WHITE
    } else if enabled {
        ink()
    } else {
        muted()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::new(14.0, semibold()), fg);
    let pad = ui.spacing().button_padding.x + 2.0;
    let icon_w = if icon.is_some() { ICON + GAP } else { 0.0 };
    let natural = pad * 2.0 + icon_w + galley.size().x;
    let size = Vec2::new(
        if full {
            ui.available_width().max(natural)
        } else {
            natural
        },
        ui.spacing().interact_size.y,
    );
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    label_info(&resp, enabled, label);
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let p = ui.painter();
    let (hovered, down) = (resp.hovered(), resp.is_pointer_button_down_on());
    match (kind, enabled) {
        (Kind::Primary, true) => {
            paint::gradient_rrect(p, rect, RADIUS, 100.0, &CTA);
        }
        (Kind::Danger, true) => {
            p.rect_filled(rect, RADIUS, DANGER_FILL);
        }
        (Kind::Tonal, true) => {
            let fill = if down {
                pal().accent_soft
            } else if hovered {
                pal().raised_hover
            } else {
                pal().panel
            };
            p.rect(
                rect,
                RADIUS,
                fill,
                Stroke::new(1.0, pal().line_strong),
                StrokeKind::Inside,
            );
        }
        (_, false) => {
            p.rect(
                rect,
                RADIUS,
                pal().raised,
                Stroke::new(1.0, pal().line),
                StrokeKind::Inside,
            );
        }
    }
    if on_fill {
        if down {
            p.rect_filled(rect, RADIUS, Color32::from_black_alpha(46));
        } else if hovered {
            p.rect_filled(rect, RADIUS, Color32::from_white_alpha(12));
        }
    }
    if resp.has_focus() {
        p.rect_stroke(
            rect.expand(2.5),
            RADIUS + 2.5,
            Stroke::new(2.0, focus_color()),
            StrokeKind::Outside,
        );
    }
    let mut x = if full {
        rect.center().x - (icon_w + galley.size().x) / 2.0
    } else {
        rect.left() + pad
    };
    if let Some(i) = icon {
        i.paint(p, egui::pos2(x + ICON / 2.0, rect.center().y), ICON, fg);
        x += ICON + GAP;
    }
    p.galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, fg);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Keyboard focus ring: cyan on the dark theme, the accent on the light one.
pub(in crate::ui) fn focus_color() -> Color32 {
    if pal().dark { CYAN } else { pal().accent }
}

/// The main action of a view (brand gradient).
pub(in crate::ui) fn primary_button(ui: &mut egui::Ui, label: &str) -> Response {
    draw(ui, Kind::Primary, None, label, false)
}

/// The main action of a view, with an icon.
/// The main action of a column: as wide as the column, with an icon.
pub(in crate::ui) fn primary_icon_button_full(ui: &mut egui::Ui, icon: Icon, label: &str) -> Response {
    draw(ui, Kind::Primary, Some(icon), label, true)
}

/// The main action of a form: as wide as the form.
pub(in crate::ui) fn primary_button_full(ui: &mut egui::Ui, label: &str) -> Response {
    draw(ui, Kind::Primary, None, label, true)
}

pub(in crate::ui) fn primary_icon_button(ui: &mut egui::Ui, icon: Icon, label: &str) -> Response {
    draw(ui, Kind::Primary, Some(icon), label, false)
}

pub(in crate::ui) fn danger_button(ui: &mut egui::Ui, label: &str) -> Response {
    draw(ui, Kind::Danger, None, label, false)
}

/// A secondary action with an icon.
pub(in crate::ui) fn tonal_button(ui: &mut egui::Ui, icon: Option<Icon>, label: &str) -> Response {
    draw(ui, Kind::Tonal, icon, label, false)
}

/// A square, borderless icon button (it needs a tooltip: the icon alone does not say what it does).
pub(in crate::ui) fn icon_button(ui: &mut egui::Ui, icon: Icon, tip: &str) -> Response {
    icon_button_tinted(ui, icon, tip, None)
}

/// An icon button whose icon keeps `tint` (for a state such as "favourite"), brightening on hover otherwise.
pub(in crate::ui) fn icon_button_tinted(ui: &mut egui::Ui, icon: Icon, tip: &str, tint: Option<Color32>) -> Response {
    icon_button_full(ui, icon, tip, tint, false)
}

/// An icon button with a small dot at its corner: something here needs a look.
pub(in crate::ui) fn icon_button_badged(ui: &mut egui::Ui, icon: Icon, tip: &str, badge: bool) -> Response {
    icon_button_full(ui, icon, tip, None, badge)
}

fn icon_button_full(ui: &mut egui::Ui, icon: Icon, tip: &str, tint: Option<Color32>, badge: bool) -> Response {
    let size = ui.spacing().interact_size.y;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    label_info(&resp, ui.is_enabled(), tip);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let hovered = resp.hovered() && ui.is_enabled();
        if resp.is_pointer_button_down_on() {
            p.rect_filled(rect, RADIUS, pal().accent_soft);
        } else if hovered {
            p.rect_filled(rect, RADIUS, pal().raised_hover);
        }
        if resp.has_focus() {
            p.rect_stroke(
                rect.expand(1.5),
                RADIUS + 1.5,
                Stroke::new(2.0, focus_color()),
                StrokeKind::Outside,
            );
        }
        let color = match tint {
            Some(c) if ui.is_enabled() => c,
            _ if !ui.is_enabled() => pal().line_strong,
            _ if hovered => ink(),
            _ => muted(),
        };
        icon.paint(p, rect.center(), 18.0, color);
        if badge {
            let c = rect.center() + Vec2::new(9.0, -9.0);
            p.circle_filled(c, 6.5, pal().bg_top);
            p.circle_filled(c, 4.5, ATTENTION);
        }
    }
    resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand)
}

/// A row of mutually exclusive choices, each with an icon and a word. Returns whether the choice changed.
pub(in crate::ui) fn segmented<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, Icon, &str)],
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (v, icon, label) in options {
            let selected = *value == *v;
            let (fg, font) = if selected {
                (accent_text(), semibold())
            } else {
                (ink(), crate::ui::theme::medium())
            };
            let galley = ui
                .painter()
                .layout_no_wrap((*label).to_string(), FontId::new(14.0, font), fg);
            let size = Vec2::new(galley.size().x + ICON + GAP + 32.0, ui.spacing().interact_size.y);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, *label));
            let p = ui.painter();
            let (fill, stroke) = match (selected, resp.hovered()) {
                (true, _) => (pal().accent_soft, Stroke::new(1.5, pal().accent)),
                (false, true) => (pal().raised_hover, Stroke::new(1.0, pal().line_strong)),
                (false, false) => (pal().raised, Stroke::new(1.0, pal().line)),
            };
            p.rect(rect, RADIUS, fill, stroke, StrokeKind::Inside);
            if resp.has_focus() {
                p.rect_stroke(
                    rect.expand(2.5),
                    RADIUS + 2.5,
                    Stroke::new(2.0, focus_color()),
                    StrokeKind::Outside,
                );
            }
            icon.paint(
                p,
                egui::pos2(rect.left() + 16.0 + ICON / 2.0, rect.center().y),
                ICON,
                fg,
            );
            p.galley(
                egui::pos2(rect.left() + 16.0 + ICON + GAP, rect.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !selected {
                *value = *v;
                changed = true;
            }
        }
    });
    changed
}

/// A quiet text action (accent colour, underline on hover): for the third and fourth things a person might do.
pub(in crate::ui) fn text_button(ui: &mut egui::Ui, label: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::new(13.5, semibold()), accent_text());
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(8.0, 10.0), Sense::click());
    label_info(&resp, ui.is_enabled(), label);
    let p = ui.painter();
    let pos = rect.center() - galley.size() / 2.0;
    p.galley(pos, galley.clone(), accent_text());
    if resp.hovered() {
        let y = pos.y + galley.size().y;
        p.hline(pos.x..=pos.x + galley.size().x, y, Stroke::new(1.0, accent_text()));
    }
    if resp.has_focus() {
        p.rect_stroke(rect, 6.0, Stroke::new(2.0, focus_color()), StrokeKind::Outside);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) enum Tone {
    Neutral,
    Accent,
    Ok,
    Warn,
    Danger,
}

impl Tone {
    pub(in crate::ui) fn colors(self) -> (Color32, Color32) {
        let p = pal();
        match self {
            Tone::Neutral => (muted(), p.raised),
            Tone::Accent => (accent_text(), p.accent_soft),
            Tone::Ok => (good(), p.ok_soft),
            Tone::Warn => (warn(), p.warn_soft),
            Tone::Danger => (danger(), p.danger_soft),
        }
    }
}

/// A small rounded label for a state ("Debole", "3 da sistemare"). The words carry the meaning; the colour only
/// supports it.
pub(in crate::ui) fn pill(ui: &mut egui::Ui, tone: Tone, label: &str) -> Response {
    let (fg, bg) = tone.colors();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::new(12.0, semibold()), fg);
    let size = galley.size() + Vec2::new(18.0, 8.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    ui.painter().rect_filled(rect, rect.height() / 2.0, bg);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp
}
