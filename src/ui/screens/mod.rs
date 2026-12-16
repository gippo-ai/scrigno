//! Whole-window screens. Lock, create account, emergency kit and "already open" share one frame: a deep brand panel
//! on the left, and the form in a card on the right.

mod busy;
mod create;
mod emergency_kit;
mod lock;
mod main;

pub(in crate::ui) use emergency_kit::{kit_file_name, kit_text};

use crate::ui::App;
use crate::ui::brand::Brand;
use crate::ui::icons::Icon;
use crate::ui::paint::{self, HERO};
use crate::ui::theme::{CYAN, VIOLET, bold};
use crate::ui::widgets::{card_frame, language_combo};
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Margin, Rect, Sense, UiBuilder, Vec2};

/// Words of the brand panel (the line is the brand kit's own).
fn headline() -> &'static str {
    t!("Your passwords,\nalways safe.", "Le tue password,\nsempre al sicuro.")
}
fn pitch() -> &'static str {
    t!(
        "One place for logins, digital identities and SSH keys, encrypted on your computer.",
        "Un unico spazio per credenziali, identità digitali e chiavi SSH, cifrato sul tuo computer."
    )
}
fn points() -> [(Icon, &'static str); 3] {
    [
        (
            Icon::Lock,
            t!("Encrypted on your device", "Cifrato sul tuo dispositivo"),
        ),
        (
            Icon::CloudOff,
            t!("No cloud, no online account", "Nessun cloud, nessun account online"),
        ),
        (
            Icon::ShieldCheck,
            t!("Offline breach check", "Controllo delle violazioni senza rete"),
        ),
    ]
}

/// The left panel: gradient, glow, the symbol, the line, the three promises.
fn brand_panel(ui: &mut egui::Ui, rect: Rect, brand: &Brand) {
    let p = ui.painter().with_clip_rect(rect);
    paint::gradient_rrect(&p, rect, 0.0, 150.0, &HERO);
    paint::glow(
        &p,
        rect.center_top() + Vec2::new(-40.0, 0.28 * rect.height()),
        0.8 * rect.width(),
        CYAN.gamma_multiply(0.30),
    );
    paint::glow(
        &p,
        rect.right_bottom() + Vec2::new(-30.0, -20.0),
        0.75 * rect.width(),
        VIOLET.gamma_multiply(0.55),
    );
    let pad = 52.0;
    let wrap = rect.width() - 2.0 * pad;
    let white = |a: u8| Color32::from_white_alpha(a);
    let head = p.layout(headline().into(), FontId::new(36.0, bold()), Color32::WHITE, wrap);
    let pitch = p.layout(pitch().into(), FontId::proportional(15.5), white(215), wrap);
    let sym = ((rect.height() - 430.0) * 0.8).clamp(110.0, 280.0);
    let total = sym + 24.0 + head.size().y + 14.0 + pitch.size().y + 28.0 + points().len() as f32 * 34.0;
    let mut y = (rect.center().y - total / 2.0).max(rect.top() + 36.0);
    let sym_rect = Rect::from_min_size(egui::pos2(rect.left() + pad - 14.0, y), Vec2::splat(sym));
    paint::glow(&p, sym_rect.center(), sym * 0.9, CYAN.gamma_multiply(0.35));
    p.image(
        brand.symbol.id(),
        sym_rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    y += sym + 24.0;
    p.galley(egui::pos2(rect.left() + pad, y), head.clone(), Color32::WHITE);
    y += head.size().y + 14.0;
    p.galley(egui::pos2(rect.left() + pad, y), pitch.clone(), white(215));
    y += pitch.size().y + 28.0;
    for (icon, text) in points() {
        let c = egui::pos2(rect.left() + pad + 14.0, y + 14.0);
        p.circle_filled(c, 14.0, white(30));
        icon.paint(&p, c, 15.0, Color32::WHITE);
        p.text(
            egui::pos2(c.x + 26.0, c.y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(14.0),
            white(235),
        );
        y += 34.0;
    }
}

impl App {
    /// The whole-window frame around a form of `width` points.
    fn centered_card(ui: &mut egui::Ui, brand: &Brand, width: f32, add: impl FnOnce(&mut egui::Ui)) {
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let rect = ui.max_rect();
            paint::backdrop(ui.painter(), rect);
            let panel_w = (rect.width() * 0.44).clamp(380.0, 560.0);
            brand_panel(
                ui,
                Rect::from_min_size(rect.min, Vec2::new(panel_w, rect.height())),
                brand,
            );
            let form = Rect::from_min_max(egui::pos2(rect.left() + panel_w, rect.top()), rect.max);
            let mut inner = ui.new_child(
                UiBuilder::new()
                    .max_rect(form.shrink2(Vec2::new(24.0, 0.0)))
                    .layout(Layout::top_down(Align::Center)),
            );
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut inner, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space((form.height() * 0.1).max(24.0));
                        card_frame().inner_margin(Margin::same(32)).show(ui, |ui| {
                            ui.set_width(width);
                            ui.with_layout(Layout::top_down(Align::Min), add);
                        });
                        ui.add_space(24.0);
                    });
                });
        });
    }

    /// The language picker at the foot of a form shown before unlocking: a person can switch before anything else.
    fn language_footer(ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut lang = crate::i18n::lang();
                language_combo(ui, &mut lang);
                if lang != crate::i18n::lang() {
                    crate::ui::appearance::set_language(lang);
                }
            });
        });
    }

    /// The symbol, centred, at the head of a form.
    fn logo(ui: &mut egui::Ui, brand: &Brand) {
        let (rect, _) = ui.allocate_exact_size(brand.symbol_small.size, Sense::hover());
        ui.painter().image(
            brand.symbol_small.id(),
            rect,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}
