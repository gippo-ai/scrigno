//! Home: where things stand (the item count, the security score) and the way into everything else (the items changed
//! last, the categories).

use super::home_facts::{plural, quick_copy};
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::state::Nav;
use crate::ui::theme::{ELECTRIC, accent_text, ink, medium, muted, pal, semibold};
use crate::ui::widgets::{
    CARD_RADIUS, PANEL_RADIUS, card_frame, paint_category_tile, paint_hero_tile, paint_icon, paint_score_ring, pill,
    primary_icon_button, score_tone, tonal_button,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Margin, RichText, Sense, Shadow, Stroke, StrokeKind, UiBuilder, Vec2,
};

const TILE_H: f32 = 196.0;

impl App {
    pub(in crate::ui) fn home_page(&mut self, ui: &mut egui::Ui) {
        let Some(f) = self.home_facts() else { return };
        let mut go: Option<Nav> = None;
        let mut open: Option<String> = None;
        let mut copy: Option<(String, &'static str)> = None;
        let mut new_item = false;
        let mark = (self.brand.watermark.id(), self.brand.watermark.size);

        egui::ScrollArea::vertical()
            .id_salt("home")
            .content_margin(Margin {
                left: 0,
                right: 0,
                top: 0,
                bottom: 28,
            })
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(tf!("Hi, {}", "Ciao, {}", f.name))
                        .size(30.0)
                        .family(semibold())
                        .color(ink()),
                );
                let status = if f.total == 0 {
                    t!(
                        "Your vault is empty: add your first password.",
                        "Il tuo archivio è vuoto: aggiungi la prima password."
                    )
                    .to_string()
                } else if f.problems.is_empty() {
                    t!(
                        "No problems found in your passwords.",
                        "Nessun problema rilevato nelle tue password."
                    )
                    .to_string()
                } else {
                    let n = plural(f.flagged, t!("item", "elemento"), t!("items", "elementi"));
                    tf!("{n} to review.", "{n} da controllare.")
                };
                ui.label(RichText::new(status).size(15.0).color(muted()));
                ui.add_space(22.0);

                if f.total == 0 {
                    card_frame().inner_margin(Margin::same(28)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(t!("Start here", "Comincia da qui"))
                                .size(18.0)
                                .family(semibold())
                                .color(ink()),
                        );
                        ui.label(
                            RichText::new(t!(
                                "Add a login, a card or an SSH key: it stays encrypted on your computer.",
                                "Aggiungi un login, una carta o una chiave SSH: resta cifrato sul tuo computer."
                            ))
                            .color(muted()),
                        );
                        ui.add_space(10.0);
                        if primary_icon_button(ui, Icon::Plus, t!("New item", "Nuovo elemento")).clicked() {
                            new_item = true;
                        }
                    });
                    return;
                }

                // --- the two tiles -------------------------------------------------------------------------
                let width = ui.available_width();
                let gap = 18.0;
                let hero_w = ((width - gap) * 0.38).round();
                let (row, _) = ui.allocate_exact_size(Vec2::new(width, TILE_H), Sense::hover());
                let hero = egui::Rect::from_min_size(row.min, Vec2::new(hero_w, TILE_H));
                let sec = egui::Rect::from_min_max(egui::pos2(hero.right() + gap, row.top()), row.max);

                let resp = ui.interact(hero, ui.scope_id().with("hero"), Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, t!("All items", "Tutti gli elementi"))
                });
                let p = ui.painter();
                // the watermark only where it does not run into the digits
                let watermark = (hero.width() >= 340.0).then(|| {
                    let at = egui::pos2(hero.right() - 78.0, hero.center().y + 6.0);
                    (mark.0, egui::Rect::from_center_size(at, mark.1 * 0.68), 40)
                });
                paint_hero_tile(p, hero, watermark);
                if resp.hovered() {
                    p.rect_filled(hero, PANEL_RADIUS, Color32::from_white_alpha(16));
                }
                if resp.has_focus() {
                    p.rect_stroke(
                        hero.expand(3.0),
                        PANEL_RADIUS + 3,
                        Stroke::new(2.0, ELECTRIC),
                        StrokeKind::Outside,
                    );
                }
                let x = hero.left() + 26.0;
                p.text(
                    egui::pos2(x, hero.top() + 34.0),
                    Align2::LEFT_CENTER,
                    t!("All items", "Tutti gli elementi"),
                    FontId::new(15.0, medium()),
                    Color32::from_white_alpha(225),
                );
                p.text(
                    egui::pos2(x, hero.top() + 94.0),
                    Align2::LEFT_CENTER,
                    f.total.to_string(),
                    FontId::new(60.0, crate::ui::theme::bold()),
                    Color32::WHITE,
                );
                p.text(
                    egui::pos2(x, hero.bottom() - 30.0),
                    Align2::LEFT_CENTER,
                    format!(
                        "{} · {}",
                        plural(f.vaults, t!("vault", "archivio"), t!("vaults", "archivi")),
                        plural(f.favs, t!("favorite", "preferito"), t!("favorites", "preferiti"))
                    ),
                    FontId::proportional(13.5),
                    Color32::from_white_alpha(215),
                );
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    go = Some(Nav::All);
                }

                // the security card
                ui.painter().add(
                    Shadow {
                        offset: [0, 14],
                        blur: 40,
                        spread: 0,
                        color: pal().shadow,
                    }
                    .as_shape(sec, PANEL_RADIUS),
                );
                ui.painter().rect(
                    sec,
                    PANEL_RADIUS,
                    pal().glass,
                    Stroke::new(1.0, pal().glass_edge),
                    StrokeKind::Inside,
                );
                if let Some(score) = f.score {
                    let ring_c = egui::pos2(sec.left() + 24.0 + 60.0, sec.center().y);
                    paint_score_ring(ui.painter(), ring_c, 120.0, score, false, pal().line, ink());
                    let text_x = sec.left() + 24.0 + 120.0 + 26.0;
                    let mut col = ui.new_child(UiBuilder::new().max_rect(egui::Rect::from_min_max(
                        egui::pos2(text_x, sec.top() + 22.0),
                        egui::pos2(sec.right() - 24.0, sec.bottom() - 22.0),
                    )));
                    col.horizontal(|ui| {
                        ui.label(
                            RichText::new(t!("Security", "Sicurezza"))
                                .size(17.0)
                                .family(semibold())
                                .color(ink()),
                        );
                        let st = crate::watchtower::score_strength(score);
                        pill(ui, score_tone(score), st.label());
                    });
                    col.spacing_mut().item_spacing.y = 6.0;
                    col.spacing_mut().interact_size.y = 22.0;
                    col.add_space(2.0);
                    if f.problems.is_empty() {
                        col.horizontal(|ui| {
                            Icon::CircleCheck.show(ui, 16.0, pal().ok);
                            ui.label(RichText::new(t!("No problems found", "Nessun problema rilevato")).color(muted()));
                        });
                    }
                    for (title, n) in f.problems.iter().take(2) {
                        col.horizontal(|ui| {
                            Icon::CircleAlert.show(ui, 16.0, pal().warn);
                            ui.label(RichText::new(format!("{title}: {n}")).color(ink()));
                        });
                    }
                    let btn = egui::Rect::from_min_size(
                        egui::pos2(text_x, sec.bottom() - 22.0 - 36.0),
                        Vec2::new(230.0, 36.0),
                    );
                    let mut b = ui.new_child(UiBuilder::new().max_rect(btn));
                    if tonal_button(
                        &mut b,
                        Some(Icon::ArrowRight),
                        t!("Open the overview", "Apri la panoramica"),
                    )
                    .clicked()
                    {
                        go = Some(Nav::Watchtower);
                    }
                }

                // --- recent items --------------------------------------------------------------------------
                ui.add_space(26.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t!("Recently changed", "Modificati di recente"))
                            .size(17.0)
                            .family(semibold())
                            .color(ink()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .link(RichText::new(t!("See all", "Vedi tutti")).color(accent_text()))
                            .clicked()
                        {
                            go = Some(Nav::All);
                        }
                    });
                });
                ui.add_space(10.0);
                card_frame().inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for item in &f.recent {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::click());
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &item.title));
                        let p = ui.painter();
                        if resp.hovered() {
                            p.rect_filled(rect, 13.0, pal().raised);
                        }
                        if resp.has_focus() {
                            p.rect_stroke(rect, 13.0, Stroke::new(2.0, pal().accent), StrokeKind::Inside);
                        }
                        let tile = egui::Rect::from_min_size(rect.min + Vec2::new(12.0, 12.0), Vec2::splat(38.0));
                        paint_icon(p, tile, item.category, &item.title);
                        let tx = tile.right() + 13.0;
                        let action = item.action;
                        let reserve = if action.is_some() { 190.0 } else { 20.0 };
                        paint::text_clipped(
                            p,
                            egui::pos2(tx, rect.top() + 21.0),
                            Align2::LEFT_CENTER,
                            &item.title,
                            FontId::new(14.5, medium()),
                            ink(),
                            rect.right() - tx - reserve,
                        );
                        paint::text_clipped(
                            p,
                            egui::pos2(tx, rect.top() + 41.0),
                            Align2::LEFT_CENTER,
                            &item.subtitle,
                            FontId::proportional(12.5),
                            muted(),
                            rect.right() - tx - reserve,
                        );
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            open = Some(item.id.clone());
                        }
                        if let Some((label, what)) = action {
                            let galley =
                                ui.painter()
                                    .layout_no_wrap(label.to_string(), FontId::new(13.0, semibold()), ink());
                            let btn = egui::Rect::from_center_size(
                                egui::pos2(rect.right() - 14.0 - (galley.size().x + 28.0) / 2.0, rect.center().y),
                                Vec2::new(galley.size().x + 28.0, 32.0),
                            );
                            let br = ui.interact(btn, ui.scope_id().with(("quick", &item.id)), Sense::click());
                            br.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                            let p = ui.painter();
                            p.rect(
                                btn,
                                10.0,
                                if br.hovered() { pal().raised_hover } else { pal().raised },
                                Stroke::new(1.0, pal().line_strong),
                                StrokeKind::Inside,
                            );
                            if br.has_focus() {
                                p.rect_stroke(
                                    btn.expand(2.0),
                                    12.0,
                                    Stroke::new(2.0, pal().accent),
                                    StrokeKind::Outside,
                                );
                            }
                            p.galley(btn.center() - galley.size() / 2.0, galley, ink());
                            if br.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                copy = Some((item.id.clone(), what));
                            }
                        }
                    }
                });

                // --- quick access --------------------------------------------------------------------------
                ui.add_space(24.0);
                ui.label(
                    RichText::new(t!("Quick access", "Accesso rapido"))
                        .size(17.0)
                        .family(semibold())
                        .color(ink()),
                );
                ui.add_space(10.0);
                let cols = if ui.available_width() < 760.0 || f.cats.len() <= 6 {
                    3usize
                } else {
                    4
                };
                let cw = ((ui.available_width() - 14.0 * (cols as f32 - 1.0)) / cols as f32).floor();
                for chunk in f.cats.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        for (c, n) in chunk {
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(cw, 68.0), Sense::click());
                            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, c.plural()));
                            let p = ui.painter();
                            p.rect(
                                rect,
                                CARD_RADIUS,
                                if resp.hovered() { pal().panel } else { pal().glass },
                                Stroke::new(1.0, pal().glass_edge),
                                StrokeKind::Inside,
                            );
                            if resp.has_focus() {
                                p.rect_stroke(rect, CARD_RADIUS, Stroke::new(2.0, pal().accent), StrokeKind::Inside);
                            }
                            let tile = egui::Rect::from_min_size(rect.min + Vec2::new(14.0, 14.0), Vec2::splat(40.0));
                            paint_category_tile(p, tile, *c);
                            let tx = tile.right() + 13.0;
                            paint::text_clipped(
                                p,
                                egui::pos2(tx, rect.center().y - 10.0),
                                Align2::LEFT_CENTER,
                                c.plural(),
                                FontId::new(14.5, medium()),
                                ink(),
                                rect.right() - tx - 10.0,
                            );
                            p.text(
                                egui::pos2(tx, rect.center().y + 11.0),
                                Align2::LEFT_CENTER,
                                plural(*n, t!("item", "elemento"), t!("items", "elementi")),
                                FontId::proportional(12.5),
                                muted(),
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                go = Some(Nav::Category(*c));
                            }
                        }
                    });
                    ui.add_space(2.0);
                }
            });

        if new_item {
            self.show_new_item = true;
        }
        if let Some(nav) = go
            && self.leave_draft()
        {
            self.nav = nav;
            self.selected = None;
        }
        if let Some(id) = open
            && self.leave_draft()
        {
            self.nav = Nav::All;
            self.selected = Some(id);
        }
        if let Some((id, what)) = copy
            && let Some(value) = self.item(&id).and_then(quick_copy).map(|(_, _, v)| v.to_string())
        {
            let ctx = ui.ctx().clone();
            self.copy(&ctx, &value, what);
        }
    }
}
