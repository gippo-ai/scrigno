//! The shared look of a window that asks for a decision (an SSH signature, a secret for the command line): the well
//! with what is asking on its chip, one sentence, a white sheet of facts in a label column, and the two answers at
//! the end. Both windows read alike, so the person learns once where the program, the key and the warning are.

use crate::ui::icons::Icon;
use crate::ui::theme::{danger, ink, line, muted, semibold};
use crate::ui::widgets::{
    ROW_RADIUS, Tone, group_frame, paint_chip, paint_well, paint_well_icon, primary_button, text_button, tonal_button,
};
use eframe::egui::{self, Align, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Vec2};

/// Width of the label column of the facts.
const LABEL_W: f32 = 104.0;
/// Height of the well at the head, and in a window too low to spare it.
const WELL_H: f32 = 92.0;
const WELL_H_LOW: f32 = 54.0;
/// Under this height of the app's window the head is drawn small.
const LOW_BELOW: f32 = 700.0;

fn low(ui: &egui::Ui) -> bool {
    ui.ctx().content_rect().height() < LOW_BELOW
}

/// Room around the whole window's content (a modal has only a menu's margin of its own).
pub(super) fn padded(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// The head: the well with `icon` on its chip, the window's title and the one sentence that says who wants what.
/// `caution` is for a request with something about it the person must weigh (an unknown server, a forwarded
/// connection): the well takes the amber of "needs a look" and the icon its ink, so the window differs at a glance
/// from the ones answered every day.
pub(super) fn head(ui: &mut egui::Ui, icon: Icon, caution: bool, title: &str, sentence: &str) {
    let low = low(ui);
    let height = if low { WELL_H_LOW } else { WELL_H };
    let chip = if low { 19.0 } else { 27.0 };
    let (well, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let radius = ROW_RADIUS + 2.0;
    let p = ui.painter();
    if caution {
        let (ink, tint) = Tone::Warn.colors();
        p.rect_filled(well, radius, tint);
        paint_well(p, well, radius, well.center(), chip);
        paint_chip(p, well.center(), chip);
        icon.paint(p, well.center(), chip * 0.92, ink);
    } else {
        paint_well_icon(p, well, radius, chip, icon);
    }
    ui.add_space(if low { 8.0 } else { 14.0 });
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).size(19.0).family(semibold()).color(ink()));
        ui.add_space(2.0);
        ui.label(RichText::new(sentence).size(14.5).color(ink()));
    });
    ui.add_space(if low { 8.0 } else { 14.0 });
}

/// The rows of the sheet of facts: one per call of [`Facts::row`], with a hairline between rows.
pub(super) struct Facts<'a> {
    ui: &'a mut egui::Ui,
    rows: usize,
}

impl Facts<'_> {
    /// One fact: its name in the label column, and whatever `value` adds beside it.
    pub(super) fn row(&mut self, label: &str, value: impl FnOnce(&mut egui::Ui)) {
        let ui = &mut *self.ui;
        if self.rows > 0 {
            let (rule, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            ui.painter()
                .hline(rule.x_range().shrink(16.0), rule.center().y, Stroke::new(1.0, line()));
        }
        self.rows += 1;
        egui::Frame::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(Vec2::new(LABEL_W, 18.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(LABEL_W);
                        ui.add_space(1.0);
                        ui.label(RichText::new(label).size(12.5).color(muted()));
                    });
                    let room = ui.available_width();
                    ui.allocate_ui_with_layout(Vec2::new(room, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(room);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        value(ui);
                    });
                });
            });
    }
}

/// The sheet of facts. It scrolls when the app's window is too low for all of it, so the two answers under it are
/// always on screen.
pub(super) fn facts(ui: &mut egui::Ui, add: impl FnOnce(&mut Facts<'_>)) {
    // what the head above and the choices and answers below take, more or less
    let others = if low(ui) { 400.0 } else { 470.0 };
    let room = (ui.ctx().content_rect().height() - others).max(110.0);
    group_frame().inner_margin(Margin::ZERO).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical()
            .id_salt("decision-facts")
            .max_height(room)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                add(&mut Facts { ui, rows: 0 });
            });
    });
}

/// The main value of a fact.
pub(super) fn value(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.5).family(semibold()).color(ink())
}

/// A second line under a value: where it is kept, a path.
pub(super) fn detail(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(muted())
}

/// A fingerprint or a hash: fixed-width, so two of them can be compared by eye.
pub(super) fn code(text: impl Into<String>) -> RichText {
    RichText::new(text).monospace().size(11.5).color(muted())
}

/// A caution about one fact, on its own amber chip beside or under it (the server is not known, the program could not
/// be identified).
pub(super) fn caution(ui: &mut egui::Ui, text: &str) {
    crate::ui::widgets::pill(ui, Tone::Warn, text);
}

/// A warning the person must read before answering: a tinted row with an alert mark, under the facts.
pub(super) fn warning(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    let (_, fill) = Tone::Danger.colors();
    egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(ROW_RADIUS as u8))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (mark, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                Icon::ShieldAlert.paint(ui.painter(), mark.center(), 17.0, danger());
                ui.add(egui::Label::new(RichText::new(text).size(12.5).color(danger())).wrap());
            });
        });
}

/// A note under the facts that is not a warning: why this is asked every time, what an approval will cover.
pub(super) fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(muted())).wrap());
}

/// An answer to a window that offers three.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Answered {
    Allow,
    Deny,
    Other,
}

/// The two answers, at the end of the window: `allow` is the action, at the far end; `deny` beside it. Neither works
/// until the prompt is `armed`. Returns the answer given, if any.
pub(super) fn answers(ui: &mut egui::Ui, armed: bool, allow: &str, deny: &str) -> Option<bool> {
    answers_when(ui, armed, true, allow, deny)
}

/// The same, where `allow` has nothing to do until the window is `ready`; the other answer can be given at once.
pub(super) fn answers_when(ui: &mut egui::Ui, armed: bool, ready: bool, allow: &str, deny: &str) -> Option<bool> {
    ask(ui, armed, ready, allow, deny, None).map(|a| a == Answered::Allow)
}

/// The same, with room for a third way out at the near end.
pub(super) fn three_answers(
    ui: &mut egui::Ui,
    armed: bool,
    allow: &str,
    deny: &str,
    other: Option<&str>,
) -> Option<Answered> {
    ask(ui, armed, true, allow, deny, other)
}

fn ask(ui: &mut egui::Ui, armed: bool, ready: bool, allow: &str, deny: &str, other: Option<&str>) -> Option<Answered> {
    let mut answer = None;
    ui.add_space(14.0);
    ui.add_enabled_ui(armed, |ui| {
        // a row of its own height: laid out from the far end in a window that sizes itself, a bare layout would take
        // more room than the buttons need
        let row = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            if ui.add_enabled_ui(ready, |ui| primary_button(ui, allow)).inner.clicked() {
                answer = Some(Answered::Allow);
            }
            if tonal_button(ui, None, deny).clicked() {
                answer = Some(Answered::Deny);
            }
            if let Some(other) = other {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if text_button(ui, other).clicked() {
                        answer = Some(Answered::Other);
                    }
                });
            }
        });
    });
    answer
}
