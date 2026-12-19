//! Home activity: the items changed last (or the favourites) as white row-cards on the ground. The row opens the
//! item, with separate targets for favorite and quick copy.
use super::home_facts::Recent;
use crate::ui::icons::Icon;
use crate::ui::paint::text_clipped;
use crate::ui::theme::{accent_text, ink, medium, muted, pal, rgb, semibold};
use crate::ui::widgets::{ROW_RADIUS, RowState, card_frame, focus_color, paint_icon, paint_row_card};
use eframe::egui::{self, Align2, FontId, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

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

/// One of the two tabs of the list: the chosen one is the raised white pill.
fn filter(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> bool {
    let color = if selected { ink() } else { muted() };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::new(14.0, semibold()), color);
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 50.0, 48.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let p = ui.painter();
    let pill = rect.shrink2(vec2(0.0, 6.0));
    let radius = pill.height() / 2.0;
    if selected {
        crate::ui::paint::drop_shadow(p, pill, radius, 3, 8, pal().shadow.gamma_multiply(0.9));
        p.rect(
            pill,
            radius,
            pal().raised,
            Stroke::new(1.0, pal().glass_edge),
            StrokeKind::Inside,
        );
    } else if r.hovered() || r.is_pointer_button_down_on() {
        p.rect_filled(pill, radius, pal().well);
    }
    if r.has_focus() {
        p.rect_stroke(pill, radius, Stroke::new(2.0, focus_color()), StrokeKind::Inside);
    }
    let icon_color = if selected { accent_text() } else { color };
    icon.paint(p, rect.left_center() + vec2(22.0, 0.0), 16.0, icon_color);
    p.galley(rect.left_center() + vec2(38.0, -galley.size().y / 2.0), galley, color);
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
    // the labelled action is a pill of its own on the card; the star is a bare round target
    let wide = area.width() > 60.0;
    let radius = area.height() / 2.0;
    if r.is_pointer_button_down_on() {
        p.rect_filled(area, radius, pal().accent_soft);
    } else if r.hovered() {
        p.rect_filled(area, radius, pal().raised_hover);
    } else if wide {
        p.rect_stroke(area, radius, Stroke::new(1.0, pal().line_strong), StrokeKind::Inside);
    }
    if r.has_focus() {
        p.rect_stroke(area, radius, Stroke::new(2.0, focus_color()), StrokeKind::Inside);
    }
    let color = if selected {
        pal().warn
    } else if r.hovered() || r.has_focus() {
        accent_text()
    } else {
        muted()
    };
    if selected {
        p.rect_filled(area.shrink(3.0), radius - 3.0, pal().warn_soft);
    }
    if wide {
        // icon and label centred together in the pill, so it reads as one button, not a label pushed to one end
        let font = FontId::new(13.0, medium());
        let g = p.layout_no_wrap(label.to_string(), font, color);
        // a 16 icon, an 8 gap, the label
        let whole = 24.0 + g.size().x;
        let start = area.center() - vec2(whole / 2.0, 0.0);
        icon.paint(p, start + vec2(8.0, 0.0), 16.0, color);
        p.galley(start + vec2(24.0, -g.size().y / 2.0), g, color);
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

fn row(ui: &mut egui::Ui, item: &Recent, now: i64) -> Option<Action> {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 66.0), Sense::hover());
    let mut body = rect;
    let action_width = if w >= 650.0 { 168.0 } else { 36.0 };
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
    // the same white card an item is in the list, so "an item" looks one way everywhere
    let card = rect.shrink2(vec2(0.0, 3.0));
    let state = if r.hovered() || r.is_pointer_button_down_on() {
        RowState::Hovered
    } else {
        RowState::Rest
    };
    paint_row_card(p, card, state);
    if r.is_pointer_button_down_on() {
        p.rect_filled(card, ROW_RADIUS, pal().accent_soft);
    }
    if r.has_focus() {
        p.rect_stroke(card, ROW_RADIUS, Stroke::new(2.0, focus_color()), StrokeKind::Inside);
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
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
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
            ui.add_space(6.0);
            if crate::ui::widgets::text_button(ui, t!("See all", "Vedi tutti")).clicked() {
                action = Some(Action::SeeAll);
            }
        });
    });
    ui.add_space(2.0);
    if items.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                Icon::Star.show(ui, 20.0, muted());
                ui.label(
                    egui::RichText::new(t!(
                        "Select the star on an item to keep it here.",
                        "Seleziona la stella su un elemento per trovarlo qui."
                    ))
                    .color(muted()),
                );
            });
        });
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for item in items {
            if let Some(a) = row(ui, item, now) {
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
                        action = row(ui, &item, 2);
                    },
                );
                output.textures_delta.clear();
                (start, action)
            };
            let (origin, _) = render(vec![]);
            let mut click = |x| {
                let pos = origin + vec2(x, 33.0);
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
