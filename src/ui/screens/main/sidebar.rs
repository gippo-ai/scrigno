//! Left column, on the bare ground: the brand, the places to go, and the main action pinned at the bottom. A place is
//! a round chip with its icon and a name; the current one is the white pill.
//!
//! Below `RAIL_BELOW` points of window width it shrinks to a rail of chips (names and counts move into tooltips), which
//! gives the content the room a small window cannot spare.

use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::paint::{self, CTA};
use crate::ui::state::Nav;
use crate::ui::theme::{
    ACTION_SHADOW, ATTENTION, ATTENTION_INK, ON_ATTENTION, VIOLET, ink, muted, pal, rgb, semibold, tinted,
};
use crate::ui::widgets::{focus_color, paint_tinted_chip, primary_icon_button_full, shortcut};
use crate::vault::{Category, Item};
use eframe::egui::{self, Color32, CursorIcon, FontId, Margin, Sense, Stroke, StrokeKind, Vec2};

const WIDTH: f32 = 248.0;
const RAIL_WIDTH: f32 = 76.0;
/// Window width under which the sidebar is a rail of icons.
const RAIL_BELOW: f32 = 1000.0;
const ROW: f32 = 38.0;
const RAIL_ROW: f32 = 46.0;
const RADIUS: f32 = 13.0;

/// What a navigation row shows before its label.
enum Lead {
    Icon(Icon),
    /// An icon in the amber of "something needs a look".
    Alert(Icon),
    /// A coloured dot: a vault, whose colour the person chose.
    Dot(Color32),
}

/// What a navigation row shows after its label.
enum Tail {
    None,
    Count(usize),
    /// A count that needs attention (drawn on the amber pill).
    Alert(usize),
}

/// The surface under a row of the column: the white pill of the current place, a lighter one under the pointer.
fn row_surface(p: &egui::Painter, rect: egui::Rect, selected: bool, resp: &egui::Response) {
    if selected {
        paint::drop_shadow(p, rect, RADIUS, 4, 12, pal().shadow.gamma_multiply(0.7));
        p.rect(
            rect,
            RADIUS,
            pal().raised,
            Stroke::new(1.0, pal().glass_edge),
            StrokeKind::Inside,
        );
    } else if resp.is_pointer_button_down_on() {
        p.rect_filled(rect, RADIUS, pal().raised.gamma_multiply(0.75));
    } else if resp.hovered() {
        p.rect_filled(rect, RADIUS, pal().raised.gamma_multiply(0.45));
    }
    if resp.has_focus() {
        p.rect_stroke(rect, RADIUS, Stroke::new(2.0, focus_color()), StrokeKind::Inside);
    }
}

impl App {
    fn nav_row(&mut self, ui: &mut egui::Ui, nav: Nav, lead: Lead, label: &str, tail: Tail) {
        let rail = self.sidebar_rail;
        let selected = self.nav == nav;
        let height = if rail { RAIL_ROW } else { ROW };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        // what a screen reader announces, and the rail's tooltip: the name with its count, or what needs a look
        let full = match tail {
            Tail::None => label.to_string(),
            Tail::Count(n) => format!("{label} ({n})"),
            Tail::Alert(n) => tf!("{label}: {n} to review", "{label}: {n} da controllare"),
        };
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &full));
        let p = ui.painter();
        row_surface(p, rect, selected, &resp);
        let at = if rail {
            rect.center()
        } else {
            egui::pos2(rect.left() + 22.0, rect.center().y)
        };
        let chip = if rail { 17.0 } else { 14.0 };
        match &lead {
            Lead::Icon(i) if selected => paint_tinted_chip(p, at, chip, *i, VIOLET),
            Lead::Icon(i) => {
                p.circle_filled(at, chip, pal().well);
                i.paint(p, at, chip * 1.12, muted());
            }
            Lead::Alert(i) => paint_tinted_chip(p, at, chip, *i, ATTENTION_INK),
            Lead::Dot(c) if rail => {
                // a dot cannot be told from another in a rail: the vault's first letter goes in it
                let (fill, fg) = tinted(*c);
                p.circle_filled(at, chip, fill);
                let initial = label
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default();
                p.text(
                    at,
                    egui::Align2::CENTER_CENTER,
                    initial,
                    FontId::new(13.0, semibold()),
                    fg,
                );
            }
            Lead::Dot(c) => {
                p.circle_filled(at, chip, pal().well);
                p.circle_filled(at, 5.0, *c);
            }
        }
        if rail {
            if let Tail::Alert(_) = tail {
                let c = at + Vec2::new(13.0, -13.0);
                p.circle_filled(c, 6.5, pal().bg_top);
                p.circle_filled(c, 4.5, ATTENTION);
            }
        } else {
            let font = if selected {
                FontId::new(14.0, semibold())
            } else {
                FontId::proportional(14.0)
            };
            let limit = rect.width()
                - 62.0
                - match tail {
                    Tail::None => 0.0,
                    Tail::Count(n) | Tail::Alert(n) => 16.0 + n.to_string().len() as f32 * 8.0,
                };
            paint::text_clipped(
                p,
                egui::pos2(rect.left() + 46.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                font,
                ink(),
                limit,
            );
            match tail {
                Tail::None => {}
                Tail::Count(n) => {
                    p.text(
                        egui::pos2(rect.right() - 14.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        n.to_string(),
                        FontId::proportional(12.5),
                        muted(),
                    );
                }
                Tail::Alert(n) => {
                    let galley = p.layout_no_wrap(n.to_string(), FontId::new(12.0, semibold()), ON_ATTENTION);
                    let pill = egui::Rect::from_center_size(
                        egui::pos2(rect.right() - 12.0 - galley.size().x / 2.0 - 6.0, rect.center().y),
                        galley.size() + Vec2::new(13.0, 5.0),
                    );
                    p.rect_filled(pill, pill.height() / 2.0, ATTENTION);
                    p.galley(pill.center() - galley.size() / 2.0, galley, ON_ATTENTION);
                }
            }
        }
        let resp = if rail || label.chars().count() > 17 {
            resp.on_hover_text(&full)
        } else {
            resp
        };
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && self.leave_draft() {
            self.search.clear();
            self.nav = nav;
            self.selected = None;
        }
    }

    /// A section title that folds its rows away, with an optional "+" at its end. Returns whether the section is open
    /// and whether "+" was pressed. In the rail a section is a thin line, and its "+" an icon of its own.
    fn section(ui: &mut egui::Ui, rail: bool, key: &str, label: &str, plus_tip: Option<&str>) -> (bool, bool) {
        let id = egui::Id::unique(("side-section", key));
        if rail {
            ui.add_space(6.0);
            let line = egui::Rect::from_min_size(
                ui.cursor().min + Vec2::new(10.0, 0.0),
                Vec2::new(ui.available_width() - 20.0, 1.0),
            );
            ui.painter().rect_filled(line, 0.0, pal().line_strong);
            ui.add_space(8.0);
            let mut plus = false;
            if let Some(tip) = plus_tip {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), RAIL_ROW), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
                row_surface(ui.painter(), rect, false, &resp);
                Icon::Plus.paint(
                    ui.painter(),
                    rect.center(),
                    20.0,
                    if resp.hovered() { ink() } else { muted() },
                );
                plus = resp
                    .on_hover_text(tip)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked();
            }
            return (true, plus);
        }
        let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
        ui.add_space(12.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let p = ui.painter();
        row_surface(p, rect, false, &resp);
        (if open { Icon::ChevronDown } else { Icon::ChevronRight }).paint(
            p,
            egui::pos2(rect.left() + 22.0, rect.center().y),
            14.0,
            muted(),
        );
        p.text(
            egui::pos2(rect.left() + 46.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::new(12.5, semibold()),
            muted(),
        );
        let mut plus = false;
        if let Some(tip) = plus_tip {
            let btn = egui::Rect::from_center_size(egui::pos2(rect.right() - 20.0, rect.center().y), Vec2::splat(28.0));
            let pr = ui.interact(btn, id.with("plus"), Sense::click());
            pr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            if pr.hovered() {
                ui.painter().circle_filled(btn.center(), 14.0, pal().raised);
            }
            Icon::Plus.paint(
                ui.painter(),
                btn.center(),
                16.0,
                if pr.hovered() { ink() } else { muted() },
            );
            if pr.has_focus() {
                p.circle_stroke(btn.center(), 14.0, Stroke::new(2.0, focus_color()));
            }
            plus = pr
                .on_hover_text(tip)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked();
        }
        let mut open = open;
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !plus {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
        (open, plus)
    }

    /// The main action as an icon: the rail has no room for its words.
    fn rail_new_item(ui: &mut egui::Ui) -> bool {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t!("New item", "Nuovo elemento")));
        let p = ui.painter();
        let radius = rect.height() / 2.0;
        paint::drop_shadow(p, rect, radius, 6, 16, ACTION_SHADOW);
        paint::gradient_rrect(p, rect, radius, 100.0, &CTA);
        if resp.hovered() {
            p.rect_filled(rect, radius, Color32::from_white_alpha(12));
        }
        if resp.has_focus() {
            p.rect_stroke(
                rect.expand(2.5),
                radius + 2.5,
                Stroke::new(2.0, focus_color()),
                StrokeKind::Outside,
            );
        }
        Icon::Plus.paint(p, rect.center(), 22.0, Color32::WHITE);
        resp.on_hover_text(shortcut(t!("New item (⌘N)", "Nuovo elemento (⌘N)")))
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        let rail = ui.available_width() < RAIL_BELOW;
        self.sidebar_rail = rail;
        let flagged = self.flagged_ids().len();
        let Some(d) = self.data() else { return };
        let active: Vec<&Item> = d.items.iter().filter(|i| i.is_active()).collect();
        let total = active.len();
        let favs = active.iter().filter(|i| i.favorite).count();
        let vaults: Vec<(String, String, [u8; 3], usize)> = d
            .vaults
            .iter()
            .map(|v| {
                (
                    v.id.clone(),
                    v.name.clone(),
                    v.color,
                    active.iter().filter(|i| i.vault == v.id).count(),
                )
            })
            .collect();
        let cats: Vec<(Category, usize)> = Category::ALL
            .iter()
            .map(|c| (*c, active.iter().filter(|i| i.category == *c).count()))
            .filter(|(_, n)| *n > 0)
            .collect();
        let tags = d.all_tags();
        let brand = self.brand;
        let mut new_item = false;

        egui::Panel::left("sidebar")
            .exact_size(if rail { RAIL_WIDTH } else { WIDTH })
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 14,
                right: if rail { 14 } else { 8 },
                top: 24,
                bottom: 20,
            }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(if rail { 4.0 } else { 8.0 });
                    if rail {
                        brand.symbol_small.show(ui, Vec2::splat(40.0));
                    } else {
                        let lockup = brand.lockup();
                        lockup.show(ui, lockup.size);
                    }
                });
                ui.add_space(18.0);
                egui::Panel::bottom("sidebar-foot")
                    .show_separator_line(false)
                    .frame(egui::Frame::new())
                    .show(ui, |ui| {
                        // the main action's shadow spills past this panel: let it, or it is cut into a box
                        ui.set_clip_rect(ui.clip_rect().expand(28.0));
                        // the agent is a place of its own, not one more category: it stays in sight above the action
                        ui.add_space(8.0);
                        let agent = t!("SSH agent", "Agente SSH");
                        self.nav_row(ui, Nav::SshAgent, Lead::Icon(Icon::Terminal), agent, Tail::None);
                        ui.add_space(10.0);
                        ui.spacing_mut().interact_size.y = 44.0;
                        let clicked = if rail {
                            Self::rail_new_item(ui)
                        } else {
                            primary_icon_button_full(ui, Icon::Plus, t!("New item", "Nuovo elemento")).clicked()
                        };
                        if clicked {
                            new_item = true;
                        }
                    });
                let scroll = egui::ScrollArea::vertical()
                    .id_salt("side")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        self.nav_row(ui, Nav::Home, Lead::Icon(Icon::Home), "Home", Tail::None);
                        self.nav_row(
                            ui,
                            Nav::All,
                            Lead::Icon(Icon::Layers),
                            t!("All items", "Tutti gli elementi"),
                            Tail::Count(total),
                        );
                        self.nav_row(
                            ui,
                            Nav::Favorites,
                            Lead::Icon(Icon::Star),
                            t!("Favorites", "Preferiti"),
                            Tail::Count(favs),
                        );
                        let (lead, tail) = if flagged > 0 {
                            (Lead::Alert(Icon::ShieldAlert), Tail::Alert(flagged))
                        } else {
                            (Lead::Icon(Icon::ShieldCheck), Tail::None)
                        };
                        self.nav_row(ui, Nav::Watchtower, lead, t!("Security", "Sicurezza"), tail);

                        if !cats.is_empty()
                            && Self::section(ui, rail, "categories", t!("Categories", "Categorie"), None).0
                        {
                            for (c, n) in &cats {
                                self.nav_row(
                                    ui,
                                    Nav::Category(*c),
                                    Lead::Icon(Icon::of(*c)),
                                    c.plural(),
                                    Tail::Count(*n),
                                );
                            }
                        }
                        let (open, plus) = Self::section(
                            ui,
                            rail,
                            "vaults",
                            t!("Vaults", "Archivi"),
                            Some(t!("New vault", "Nuovo archivio")),
                        );
                        if plus {
                            self.show_new_vault = true;
                            self.new_vault_name.clear();
                        }
                        if open {
                            for (id, name, color, n) in &vaults {
                                self.nav_row(
                                    ui,
                                    Nav::Vault(id.clone()),
                                    Lead::Dot(rgb(*color)),
                                    name,
                                    Tail::Count(*n),
                                );
                            }
                        }
                        if !tags.is_empty() {
                            let (open, _) = Self::section(ui, rail, "tags", t!("Tags", "Tag"), None);
                            if open {
                                for t in &tags {
                                    self.nav_row(ui, Nav::Tag(t.clone()), Lead::Icon(Icon::Tag), t, Tail::None);
                                }
                            }
                        }
                        ui.add_space(8.0);
                    });
                // the list scrolls above the button: fade its lower edge so a cut row reads as "more below"
                let edge = scroll.inner_rect;
                if scroll.content_size.y > edge.height() + scroll.state.clamped_offset().y + 1.0 {
                    let fade =
                        egui::Rect::from_min_max(egui::pos2(edge.left(), edge.bottom() - 30.0), edge.right_bottom());
                    // the ground this low in the window, so the fade ends in what is really behind it
                    let ground = paint::ground_at(ui.ctx().content_rect(), fade.center_bottom());
                    let stops = [paint::Stop(0.0, ground.gamma_multiply(0.0)), paint::Stop(1.0, ground)];
                    paint::gradient_rrect(ui.painter(), fade, 0.0, 180.0, &stops);
                }
            });
        if new_item {
            self.show_new_item = true;
        }
    }
}
