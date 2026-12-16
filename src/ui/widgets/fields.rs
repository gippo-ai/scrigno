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
            .max_rect(rect.shrink2(Vec2::new(16.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    Icon::Search.show(&mut inner, 18.0, muted());
    let resp = inner.add(
        TextEdit::singleline(text)
            .frame(egui::Frame::NONE)
            .hint_text(hint)
            .margin(Margin::symmetric(4, 0))
            .align(egui::Align2::LEFT_CENTER)
            .min_size(Vec2::new(0.0, 46.0))
            .desired_width(f32::INFINITY),
    );
    let focused = resp.has_focus();
    let stroke = if focused {
        Stroke::new(2.0, pal().accent)
    } else {
        Stroke::new(1.0, pal().line_strong)
    };
    ui.painter().set(
        bg,
        egui::epaint::RectShape::new(rect, 14.0, pal().panel, stroke, StrokeKind::Inside),
    );
    resp
}

/// A checkbox with an edge you can see before it is ticked, a brand-blue fill when it is, and a row that is easy to hit.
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
            p.rect_filled(b, 6.0, if enabled { pal().accent } else { pal().line_strong });
            crate::ui::icons::Icon::Check.paint(p, b.center(), 14.0, egui::Color32::WHITE);
        } else {
            p.rect(
                b,
                6.0,
                pal().panel,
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
