//! Text fields drawn in the app's style.

use crate::ui::icons::Icon;
use crate::ui::theme::{ink, muted, pal};
use eframe::egui::{
    self, Align, FontId, Layout, Margin, Response, Sense, Shape, Stroke, StrokeKind, TextEdit, UiBuilder, Vec2,
};

/// A search box: an icon, a frameless text edit, and a rounded surface that shows keyboard focus. Returns the text
/// edit's response (changed, focus).
pub(in crate::ui) fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 46.0), egui::Sense::hover());
    let bg = ui.painter().add(Shape::Noop);
    let mut inner = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(18.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    Icon::Search.show(&mut inner, 18.0, muted());
    let keys = super::shortcut("⌘F");
    let show_keys = text.is_empty() && width >= 265.0;
    let width = inner.available_width() - if show_keys { 64.0 } else { 42.0 };
    let mut resp = inner
        .add(
            TextEdit::singleline(text)
                .frame(egui::Frame::NONE)
                .hint_text(hint)
                .margin(Margin::symmetric(4, 0))
                .align(egui::Align2::LEFT_CENTER)
                .min_size(Vec2::new(0.0, 46.0))
                .desired_width(width),
        )
        .accessible_name(hint);
    // egui removes focus on Escape before rendering the input.
    if (resp.has_focus() || inner.memory(|m| m.had_focus_last_frame(resp.id)))
        && inner.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        if text.is_empty() {
            resp.surrender_focus();
        } else {
            zeroize::Zeroize::zeroize(text);
            resp.mark_changed();
            resp.request_focus();
        }
    }
    if show_keys && text.is_empty() {
        let p = ui.painter();
        let g = p.layout_no_wrap(keys, FontId::new(12.0, crate::ui::theme::medium()), muted());
        let key = egui::Rect::from_center_size(
            rect.right_center() - Vec2::new(20.0 + g.size().x / 2.0, 0.0),
            Vec2::new(g.size().x + 14.0, 24.0),
        );
        p.rect(key, 7.0, pal().well, Stroke::NONE, StrokeKind::Inside);
        p.galley(key.center() - g.size() / 2.0, g, muted());
    } else if !text.is_empty() {
        inner.spacing_mut().interact_size.y = 28.0;
        if super::icon_button(&mut inner, Icon::Close, t!("Clear search", "Cancella ricerca")).clicked() {
            zeroize::Zeroize::zeroize(text);
            resp.mark_changed();
            resp.request_focus();
        }
    }
    let focused = resp.has_focus();
    let stroke = if focused {
        Stroke::new(2.0, super::focus_color())
    } else {
        Stroke::new(1.0, pal().glass_edge)
    };
    // a white pill lifted off the ground: the shadow goes under the fill, both in the slot kept for them
    let pill = egui::epaint::RectShape::new(rect, rect.height() / 2.0, pal().raised, stroke, StrokeKind::Inside);
    let shadow = egui::Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: pal().shadow.gamma_multiply(0.7),
    };
    ui.painter().set(
        bg,
        Shape::Vec(vec![shadow.as_shape(rect, rect.height() / 2.0).into(), pill.into()]),
    );
    resp
}

/// A checkbox with an edge you can see before it is ticked, the violet accent when it is, and a row that is easy to hit.
pub(in crate::ui) fn check_box(ui: &mut egui::Ui, value: &mut bool, label: impl Into<String>) -> Response {
    const BOX: f32 = 20.0;
    let label = label.into();
    let enabled = ui.is_enabled();
    let galley = ui.painter().layout(
        label.clone(),
        FontId::proportional(14.0),
        if enabled { ink() } else { muted() },
        (ui.available_width() - BOX - 12.0).max(80.0),
    );
    let size = Vec2::new(BOX + 12.0 + galley.size().x, galley.size().y.max(BOX) + 12.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *value, &label));
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let b = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.top() + 6.0), Vec2::splat(BOX));
        if *value {
            p.rect_filled(b, 7.0, if enabled { pal().accent } else { pal().line_strong });
            crate::ui::icons::Icon::Check.paint(p, b.center(), 14.0, egui::Color32::WHITE);
        } else {
            p.rect(
                b,
                7.0,
                pal().raised,
                Stroke::new(1.5, if enabled { pal().control_edge } else { pal().line_strong }),
                StrokeKind::Inside,
            );
        }
        if resp.hovered() && enabled && !*value {
            p.rect_filled(b.shrink(1.5), 5.0, pal().raised_hover);
        }
        if resp.has_focus() {
            p.rect_stroke(
                b.expand(2.5),
                8.0,
                Stroke::new(2.0, super::focus_color()),
                StrokeKind::Outside,
            );
        }
        p.galley(
            egui::pos2(
                b.right() + 12.0,
                rect.top() + 6.0 + (BOX - galley.size().y.min(BOX)) / 2.0,
            ),
            galley,
            ink(),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One of several choices: a round mark in the violet accent, a name and a quieter detail beside it, cut to one line.
pub(in crate::ui) fn radio_row(ui: &mut egui::Ui, picked: bool, name: &str, detail: &str) -> Response {
    const MARK: f32 = 18.0;
    let width = ui.available_width();
    let mut job = egui::text::LayoutJob::default();
    job.append(name, 0.0, egui::TextFormat::simple(FontId::proportional(13.5), ink()));
    if !detail.is_empty() {
        job.append(
            detail,
            8.0,
            egui::TextFormat::simple(FontId::proportional(13.0), muted()),
        );
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width((width - MARK - 10.0).max(60.0));
    let galley = ui.painter().layout_job(job);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, MARK + 10.0), Sense::click());
    let said = format!("{name} {detail}");
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, picked, &said));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let center = egui::pos2(rect.left() + MARK / 2.0 + 1.0, rect.center().y);
        let edge = if picked { pal().accent } else { pal().control_edge };
        let fill = if resp.hovered() {
            pal().raised_hover
        } else {
            pal().raised
        };
        p.circle(center, MARK / 2.0, fill, Stroke::new(1.5, edge));
        if picked {
            p.circle_filled(center, 4.5, pal().accent);
        }
        if resp.has_focus() {
            p.circle_stroke(center, MARK / 2.0 + 2.5, Stroke::new(2.0, super::focus_color()));
        }
        let at = egui::pos2(rect.left() + MARK + 10.0, rect.center().y - galley.size().y / 2.0);
        p.galley(at, galley, ink());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A drop-down with the same stroked chevron as the other icons, in place of egui's solid triangle.
/// The interface language, each one named in itself.
pub(in crate::ui) fn language_combo(ui: &mut egui::Ui, value: &mut crate::i18n::Lang) {
    combo_box("language")
        .selected_text(value.native_name())
        .show_ui(ui, |ui| {
            for l in crate::i18n::Lang::ALL {
                ui.selectable_value(value, l, l.native_name());
            }
        });
}

pub(in crate::ui) fn combo_box(id: impl std::hash::Hash + std::fmt::Debug) -> egui::ComboBox<'static> {
    egui::ComboBox::from_id_salt(id).icon(|ui, rect, visuals, _open| {
        crate::ui::icons::Icon::ChevronDown.paint(ui.painter(), rect.center(), 16.0, visuals.fg_stroke.color);
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn escape_clears_search_then_leaves_the_empty_field() {
        use eframe::egui;
        let ctx = egui::Context::default();
        crate::ui::theme::setup_style(&ctx);
        let mut query = String::from("sample");
        let mut id = None;
        for step in 0..3 {
            let mut input = egui::RawInput::default();
            if step > 0 {
                input.events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut output = ctx.run_ui(input, |ui| {
                let r = super::search_field(ui, &mut query, "Search", 300.0);
                if step == 0 {
                    r.request_focus();
                }
                id = Some(r.id);
            });
            output.textures_delta.clear();
            assert_eq!(ctx.memory(|m| m.focused()), if step == 2 { None } else { id });
            assert_eq!(query.is_empty(), step != 0);
        }
    }
}
