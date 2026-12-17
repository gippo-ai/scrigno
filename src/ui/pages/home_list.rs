//! Home activity. The row opens the item, with separate targets for favorite and quick copy.
use super::home_facts::Recent;
use crate::ui::icons::Icon;
use crate::ui::paint::text_clipped;
use crate::ui::theme::{accent_text, ink, medium, muted, pal, rgb, semibold};
use crate::ui::widgets::{card_frame, focus_color, paint_icon};
use eframe::egui::{self, Align2, FontId, Margin, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

pub(super) enum Action {
    Open(String),
    Copy(String, &'static str),
    Favorite(String),
    SeeAll,
}

fn elapsed(now: i64, updated: i64) -> String {
    let secs = now.saturating_sub(updated);
    match secs {
        0..60 => t!("Just now", "Adesso").into(),
        60..3600 => tf!("{} min ago", "{} min fa", secs / 60),
        3600..86400 => tf!("{} h ago", "{} h fa", secs / 3600),
        86400..172800 => t!("1 day ago", "1 giorno fa").into(),
        172800..604800 => tf!("{} days ago", "{} giorni fa", secs / 86400),
        _ => crate::time::fmt_time(updated)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .into(),
    }
}

fn filter(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> bool {
    let color = if selected { accent_text() } else { muted() };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::new(14.0, semibold()), color);
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 44.0, 48.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let p = ui.painter();
    if r.hovered() || r.is_pointer_button_down_on() {
        p.rect_filled(
            rect.shrink2(vec2(0.0, 6.0)),
            8.0,
            if r.is_pointer_button_down_on() {
                pal().accent_soft
            } else {
                pal().raised
            },
        );
    }
    if r.has_focus() {
        p.rect_stroke(
            rect.shrink(3.0),
            7.0,
            Stroke::new(2.0, focus_color()),
            StrokeKind::Inside,
        );
    }
    icon.paint(p, rect.left_center() + vec2(17.0, 0.0), 16.0, color);
    p.galley(rect.left_center() + vec2(34.0, -galley.size().y / 2.0), galley, color);
    if selected {
        p.rect_filled(
            Rect::from_min_max(
                rect.left_bottom() + vec2(6.0, -3.0),
                rect.right_bottom() - vec2(6.0, 0.0),
            ),
            2.0,
            color,
        );
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn action_button(ui: &egui::Ui, area: Rect, item: &Recent, icon: Icon, label: &str, selected: bool) -> bool {
    let r = ui.interact(area, ui.scope_id().with((&item.id, icon)), Sense::click());
    let name = format!("{label} · {}", item.title);
    r.widget_info(|| {
        if icon == Icon::Star {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name)
        } else {
            egui::WidgetInfo::labeled(egui::Role::Button, true, &name)
        }
    });
    let p = ui.painter();
    if r.hovered() || r.is_pointer_button_down_on() {
        p.rect_filled(
            area,
            9.0,
            if r.is_pointer_button_down_on() {
                pal().accent_soft
            } else {
                pal().raised_hover
            },
        );
    }
    if r.has_focus() {
        p.rect_stroke(area, 9.0, Stroke::new(2.0, focus_color()), StrokeKind::Inside);
    }
    let color = if selected {
        pal().warn
    } else if r.hovered() || r.has_focus() {
        accent_text()
    } else {
        muted()
    };
    if selected {
        p.rect_filled(area.shrink(3.0), 9.0, pal().warn_soft);
    }
    if area.width() > 60.0 {
        let font = FontId::new(13.0, medium());
        let g = p.layout_no_wrap(label.to_string(), font, color);
        let start = area.right_center() - vec2(g.size().x + 10.0, 0.0);
        icon.paint(p, start - vec2(17.0, 0.0), 16.0, color);
        p.galley(start - vec2(0.0, g.size().y / 2.0), g, color);
    } else {
        icon.paint(p, area.center(), 17.0, color);
    }
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    r.on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn row(ui: &mut egui::Ui, item: &Recent, first: bool, now: i64) -> Option<Action> {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 64.0), Sense::hover());
    let mut body = rect;
    let action_width = if w >= 650.0 { 186.0 } else { 36.0 };
    body.max.x -= action_width + 60.0;
    let r = ui.interact(body, ui.scope_id().with(("open-item", &item.id)), Sense::click());
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    let age = elapsed(now, item.updated);
    r.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            format!("{}, {}, {}, {}", item.title, item.category.label(), item.vault, age),
        )
    });
    let p = ui.painter();
    if !first {
        p.hline(
            rect.left() + 66.0..=rect.right() - 12.0,
            rect.top(),
            Stroke::new(1.0, pal().line),
        );
    }
    if r.is_pointer_button_down_on() || r.hovered() {
        p.rect_filled(
            body.shrink(1.0),
            10.0,
            if r.is_pointer_button_down_on() {
                pal().accent_soft
            } else {
                pal().raised
            },
        );
    }
    if r.has_focus() {
        p.rect_stroke(
            body.shrink(1.0),
            10.0,
            Stroke::new(2.0, focus_color()),
            StrokeKind::Inside,
        );
    }
    let y = rect.center().y;
    let tile = Rect::from_center_size(rect.left_center() + vec2(32.0, 0.0), vec2(38.0, 38.0));
    paint_icon(p, tile, item.category, &item.title);
    let x = tile.right() + 14.0;
    let mut limit = body.right() - 10.0;
    if w >= 750.0 {
        let at = pos2(limit - 116.0, y);
        text_clipped(
            p,
            at,
            Align2::LEFT_CENTER,
            &age,
            FontId::proportional(13.0),
            muted(),
            112.0,
        );
        limit = at.x - 16.0;
    }
    if w >= 520.0 {
        let vault = rect.left() + w * 0.385;
        if let Some(color) = item.vault_color {
            p.circle_filled(pos2(vault, y), 4.0, rgb(color));
        }
        text_clipped(
            p,
            pos2(vault + 13.0, y),
            Align2::LEFT_CENTER,
            &item.vault,
            FontId::new(13.0, medium()),
            muted(),
            limit - vault - 14.0,
        );
        limit = vault - 20.0;
    }
    let subtitle = if item.subtitle.is_empty() {
        item.category.label()
    } else {
        &item.subtitle
    };
    text_clipped(
        p,
        pos2(x, y - 10.0),
        Align2::LEFT_CENTER,
        &item.title,
        FontId::new(14.5, semibold()),
        ink(),
        limit - x,
    );
    text_clipped(
        p,
        pos2(x, y + 10.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(13.0),
        muted(),
        limit - x,
    );
    let star = Rect::from_center_size(body.right_center() + vec2(22.0, 0.0), vec2(36.0, 36.0));
    let quick = Rect::from_center_size(
        rect.right_center() - vec2(9.0 + action_width / 2.0, 0.0),
        vec2(action_width, 36.0),
    );
    let fav = if item.favorite {
        t!("Remove from favorites", "Rimuovi dai preferiti")
    } else {
        t!("Add to favorites", "Aggiungi ai preferiti")
    };
    // egui uses the previous frame for hit-testing. Register every control even
    // on frames where a sibling was clicked.
    let toggle = action_button(ui, star, item, Icon::Star, fav, item.favorite);
    let quick_action = match item.action {
        Some((label, what)) => {
            action_button(ui, quick, item, Icon::Copy, label, false).then(|| Action::Copy(item.id.clone(), what))
        }
        None => action_button(
            ui,
            quick,
            item,
            Icon::ChevronRight,
            t!("Open item", "Apri elemento"),
            false,
        )
        .then(|| Action::Open(item.id.clone())),
    };
    if toggle {
        return Some(Action::Favorite(item.id.clone()));
    }
    if quick_action.is_some() {
        return quick_action;
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        .then(|| Action::Open(item.id.clone()))
}

pub(super) fn activity(ui: &mut egui::Ui, items: &[Recent], favorites: &mut bool) -> Option<Action> {
    let mut action = None;
    let now = crate::time::now();
    card_frame().inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.add_space(3.0);
            let recent = if ui.available_width() < 570.0 {
                t!("Recent", "Recenti")
            } else {
                t!("Recently changed", "Modificati di recente")
            };
            if filter(ui, Icon::Clock, recent, !*favorites) {
                *favorites = false;
            }
            if filter(ui, Icon::Star, t!("Favorites", "Preferiti"), *favorites) {
                *favorites = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(10.0);
                if crate::ui::widgets::text_button(ui, t!("See all", "Vedi tutti")).clicked() {
                    action = Some(Action::SeeAll);
                }
            });
        });
        let at = ui.cursor().min;
        ui.painter()
            .hline(at.x..=at.x + ui.available_width(), at.y, Stroke::new(1.0, pal().line));
        ui.add_space(4.0);
        if items.is_empty() {
            ui.add_space(22.0);
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                Icon::Star.show(ui, 20.0, muted());
                ui.label(
                    egui::RichText::new(t!(
                        "Select the star on an item to keep it here.",
                        "Seleziona la stella su un elemento per trovarlo qui."
                    ))
                    .color(muted()),
                );
            });
            ui.add_space(22.0);
        }
        for (index, item) in items.iter().enumerate() {
            if let Some(a) = row(ui, item, index == 0, now) {
                action = Some(a);
            }
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput};
    #[test]
    fn opening_favoriting_and_copying_have_separate_targets() {
        let ctx = egui::Context::default();
        crate::ui::theme::setup_style(&ctx);
        let item = Recent {
            id: "test".into(),
            title: "Account".into(),
            category: crate::vault::Category::Login,
            subtitle: String::new(),
            vault: "Personal".into(),
            vault_color: None,
            updated: 1,
            favorite: false,
            action: Some(("Copy password", "Password")),
        };
        for width in [560.0, 680.0, 960.0] {
            let mut start = egui::Pos2::ZERO;
            let mut render = |events| {
                let mut action = None;
                let mut output = ctx.run_ui(
                    RawInput {
                        events,
                        ..RawInput::default()
                    },
                    |ui| {
                        ui.set_width(width);
                        start = ui.cursor().min;
                        action = row(ui, &item, true, 2);
                    },
                );
                output.textures_delta.clear();
                (start, action)
            };
            let (origin, _) = render(vec![]);
            let mut click = |x| {
                let pos = origin + vec2(x, 32.0);
                let pointer = |pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                render(vec![Event::PointerMoved(pos), pointer(true)]);
                render(vec![pointer(false)]).1
            };
            assert!(matches!(click(100.0), Some(Action::Open(_))));
            let star = if width >= 650.0 { width - 224.0 } else { width - 74.0 };
            assert!(matches!(click(star), Some(Action::Favorite(_))));
            assert!(
                matches!(click(width - 25.0), Some(Action::Copy(_, "Password"))),
                "copy at {width}"
            );
        }
    }

    #[test]
    fn activity_times_are_bounded_and_do_not_turn_future_dates_into_negative_ages() {
        let now = 1_700_000_000;
        for offset in [0, 59, 60, 3599, 3600, 86399, 86400, 604799, 604800] {
            assert!(!super::elapsed(now, now - offset).is_empty());
        }
        assert_eq!(super::elapsed(0, 86400), "1970-01-02");
        assert!(!super::elapsed(now, i64::MIN).is_empty());
    }
}
