//! Choose the category of a new item.

use crate::ui::App;
use crate::ui::theme::{ink, muted, raised};
use crate::ui::widgets::{focus_color, paint_category_tile};
use crate::vault::Category;
use eframe::egui::{self, CornerRadius, RichText, Sense, Stroke, StrokeKind, Vec2};

impl App {
    pub(in crate::ui) fn new_item_window(&mut self, ctx: &egui::Context) {
        if !self.show_new_item {
            return;
        }
        let mut open = true;
        let mut chosen = None;
        egui::Window::new(t!("New item", "Nuovo elemento"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(RichText::new(t!("What do you want to save?", "Cosa vuoi salvare?")).color(muted()));
                ui.add_space(6.0);
                for c in Category::ALL {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, c.label()));
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(6), raised());
                    }
                    if resp.has_focus() {
                        let ring = Stroke::new(2.0, focus_color());
                        ui.painter()
                            .rect_stroke(rect, CornerRadius::same(6), ring, StrokeKind::Inside);
                    }
                    // the kind of thing, never a letter: every category gets its icon here
                    let icon = egui::Rect::from_min_size(rect.min + Vec2::new(6.0, 6.0), Vec2::splat(28.0));
                    paint_category_tile(ui.painter(), icon, c);
                    ui.painter().text(
                        egui::pos2(icon.right() + 12.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        c.label(),
                        egui::FontId::proportional(14.0),
                        ink(),
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        chosen = Some(c);
                    }
                }
            });
        if let Some(c) = chosen {
            self.start_new_item(c);
            self.show_new_item = false;
        } else if !open {
            self.show_new_item = false;
        }
    }
}
