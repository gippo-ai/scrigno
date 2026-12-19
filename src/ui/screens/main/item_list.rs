//! Middle column: the items of the current destination, each a white row-card on the ground. Under the title a thin
//! bar says how the items shown stand (fine, to review, critical), with the same three counts in words. The selected
//! row is lifted and edged with the accent; a star at a row's end marks a favourite, a shield an item with a problem.

use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::paint::text_clipped;
use crate::ui::state::{Nav, Sort};
use crate::ui::theme::{ATTENTION, ink, medium, muted, pal, semibold};
use crate::ui::widgets::{RowState, combo_box, focus_color, paint_icon, paint_row_card, primary_icon_button};
use crate::watchtower::Issue;
use eframe::egui::{self, Align, Align2, FontId, Layout, Margin, RichText, Sense, Stroke, Vec2};

const ROW: f32 = 60.0;

/// Room the list keeps at its right end (its scroll bar's): the title row and the health bar stop there too, so the
/// column has one right edge.
const EDGE: f32 = 4.0;

/// How the items shown stand, as the bar under the title: a segment for each state, as long as its share, and each
/// state again in words with its count (the colour is never the only signal).
fn health_bar(ui: &mut egui::Ui, fine: usize, review: usize, critical: usize) {
    let total = fine + review + critical;
    if total == 0 {
        return;
    }
    let states = [
        (fine, pal().ok, t!("Fine", "A posto")),
        (review, ATTENTION, t!("To review", "Da rivedere")),
        (critical, pal().danger, t!("Critical", "Critici")),
    ];
    // as wide as the cards under it (`EDGE` is the room the list keeps at its end)
    let width = ui.available_width() - EDGE;
    let (bar, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    // the cards start `EDGE` in: so does the bar
    let bar = bar.with_min_x(bar.left() + EDGE);
    let p = ui.painter();
    let gap = 4.0;
    let shown = states.iter().filter(|(n, ..)| *n > 0).count() as f32;
    let room = bar.width() - gap * (shown - 1.0);
    let mut x = bar.left();
    for (n, color, _) in states.iter().filter(|(n, ..)| *n > 0) {
        let w = (room * *n as f32 / total as f32).max(6.0);
        let seg = egui::Rect::from_min_size(egui::pos2(x, bar.top()), Vec2::new(w, 6.0));
        p.rect_filled(seg, 3.0, *color);
        x += w + gap;
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(EDGE);
        for (n, color, label) in states.iter().filter(|(n, ..)| *n > 0) {
            let galley = ui
                .painter()
                .layout_no_wrap(format!("{label} {n}"), FontId::new(12.0, medium()), ink());
            let size = Vec2::new(galley.size().x + 28.0, 24.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{label}: {n}")));
            let p = ui.painter();
            p.rect(
                rect,
                12.0,
                pal().raised,
                Stroke::new(1.0, pal().glass_edge),
                egui::StrokeKind::Inside,
            );
            p.circle_filled(egui::pos2(rect.left() + 11.0, rect.center().y), 3.5, *color);
            p.galley(
                egui::pos2(rect.left() + 20.0, rect.center().y - galley.size().y / 2.0),
                galley,
                ink(),
            );
        }
    });
}

impl App {
    pub(super) fn item_list(&mut self, ui: &mut egui::Ui) {
        let flagged = self.flagged_ids();
        let critical: std::collections::HashSet<String> = self
            .review()
            .map(|r| {
                let grave = |i: &Issue| matches!(i, Issue::Breached | Issue::Expired);
                let ids = r.by_issue.into_iter().filter(|(i, _)| grave(i));
                ids.flat_map(|(_, ids)| ids).collect()
            })
            .unwrap_or_default();
        let Some(s) = &self.session else { return };
        let items = Self::visible_items(&s.data.items, &self.nav, &self.search, self.sort);
        let title = match &self.nav {
            Nav::All => t!("All items", "Tutti gli elementi").to_string(),
            Nav::Favorites => t!("Favorites", "Preferiti").into(),
            Nav::Vault(v) => self.data().map(|d| d.vault_name(v)).unwrap_or_default(),
            Nav::Category(c) => c.plural().into(),
            Nav::Tag(t) => format!("# {t}"),
            Nav::Archive => t!("Archived", "Archiviati").into(),
            Nav::Trash => t!("Recently deleted", "Eliminati di recente").into(),
            _ => String::new(),
        };
        let vault_names: std::collections::HashMap<String, String> = self
            .data()
            .map(|d| d.vaults.iter().map(|v| (v.id.clone(), v.name.clone())).collect())
            .unwrap_or_default();
        let show_vault = matches!(self.nav, Nav::All | Nav::Favorites | Nav::Category(_) | Nav::Tag(_));
        // up and down move through the list when nothing else has the keyboard
        let mut moved = false;
        if self.draft.is_none() && !items.is_empty() && ui.memory(|m| m.focused().is_none()) {
            let (down, up) = ui.input(|i| (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp)));
            if down || up {
                let at = items.iter().position(|i| Some(&i.id) == self.selected.as_ref());
                let next = match (at, down) {
                    (None, _) => 0,
                    (Some(p), true) => (p + 1).min(items.len() - 1),
                    (Some(p), false) => p.saturating_sub(1),
                };
                self.selected = Some(items[next].id.clone());
                moved = true;
            }
        }
        let mut clicked = None;
        let selected_id = if self.draft.as_ref().map(|d| d.is_new) == Some(true) {
            None
        } else {
            self.selected.clone()
        };
        // Reveal a selection made from another screen just once. Ordinary scrolling
        // must never snap the user back to an older selection.
        let selection = selected_id.as_ref().map(|id| ui.scope_id().with(id));
        let key = ui.scope_id().with("last-list-selection");
        let reveal = ui.data_mut(|d| {
            let previous = d.get_temp::<Option<egui::Id>>(key).flatten();
            d.insert_temp(key, selection);
            selection != previous
        });
        let searching = !self.search.trim().is_empty();
        let query = self.search.trim().to_string();
        let trash = self.nav == Nav::Trash;
        // what an empty list means depends on the list
        let empty_hint = match self.nav {
            Nav::Trash => t!(
                "Deleted items stay here for 30 days.",
                "Gli elementi eliminati restano qui per 30 giorni."
            ),
            Nav::Archive => t!(
                "Archived items stay here, out of the lists and search.",
                "Gli elementi archiviati restano qui, fuori dagli elenchi e dalla ricerca."
            ),
            Nav::Favorites => t!(
                "Add an item to favorites with the star on its page.",
                "Aggiungi un elemento ai preferiti con la stella nella sua scheda."
            ),
            _ => t!(
                "The items you add will appear in this list.",
                "Gli elementi che aggiungi compariranno in questo elenco."
            ),
        };
        let list_w = super::list_width(ui.available_width());
        // how the items shown stand: only where a review means something (not the archive, not the bin)
        let health = (!matches!(self.nav, Nav::Archive | Nav::Trash)).then(|| {
            let critical = items.iter().filter(|i| critical.contains(&i.id)).count();
            let review = items.iter().filter(|i| flagged.contains(&i.id)).count() - critical;
            (items.len() - review - critical, review, critical)
        });
        let mut new_item = false;
        let sort = &mut self.sort;
        egui::Panel::left("list")
            .exact_size(list_w)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 20,
                right: 2,
                top: 2,
                bottom: 0,
            }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let narrow = ui.available_width() < 335.0;
                    let width = (ui.available_width() - if narrow { 104.0 } else { 124.0 }).max(60.0);
                    let count = items.len().to_string();
                    let font = FontId::new(if narrow { 17.0 } else { 20.0 }, semibold());
                    let count_width = ui
                        .painter()
                        .layout_no_wrap(count.clone(), FontId::proportional(13.0), muted())
                        .size()
                        .x;
                    let (rect, label) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::hover());
                    let heading = format!("{title} ({count})");
                    label.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, &heading));
                    label.on_hover_text(heading);
                    let start = rect.left_center() + Vec2::new(4.0, 0.0);
                    let used = text_clipped(
                        ui.painter(),
                        start,
                        Align2::LEFT_CENTER,
                        &title,
                        font,
                        ink(),
                        width - count_width - 15.0,
                    );
                    ui.painter().text(
                        start + Vec2::new(used + 8.0, 1.5),
                        Align2::LEFT_CENTER,
                        count,
                        FontId::proportional(13.0),
                        muted(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(EDGE);
                        combo_box("sort")
                            .selected_text(match *sort {
                                Sort::Title => t!("Title", "Titolo"),
                                Sort::Updated => t!("Modified", "Modificati"),
                                Sort::Created => t!("Created", "Creati"),
                            })
                            .width(if narrow { 92.0 } else { 104.0 })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(sort, Sort::Title, t!("Title", "Titolo"));
                                ui.selectable_value(sort, Sort::Updated, t!("Modified", "Modificati"));
                                ui.selectable_value(sort, Sort::Created, t!("Created", "Creati"));
                            });
                    });
                });
                ui.add_space(6.0);
                if let Some((fine, review, critical)) = health
                    && review + critical > 0
                {
                    health_bar(ui, fine, review, critical);
                    ui.add_space(6.0);
                }
                if trash && !items.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(t!(
                                "Items are deleted for good after 30 days.",
                                "Gli elementi vengono eliminati definitivamente dopo 30 giorni."
                            ))
                            .size(12.0)
                            .color(muted()),
                        );
                    });
                }
                egui::ScrollArea::vertical()
                    .id_salt("items")
                    .content_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: 0,
                        bottom: 24,
                    })
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        if items.is_empty() {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                let (icon, head, hint) = if searching {
                                    (
                                        Icon::Search,
                                        tf!("No results for “{query}”", "Nessun risultato per «{query}»"),
                                        t!(
                                            "Check the spelling or try a shorter word.",
                                            "Controlla l'ortografia o prova una parola più breve.",
                                        ),
                                    )
                                } else {
                                    (
                                        Icon::Layers,
                                        t!("Nothing here yet", "Qui non c'è ancora nulla").to_string(),
                                        empty_hint,
                                    )
                                };
                                let (well, _) = ui
                                    .allocate_exact_size(Vec2::new(ui.available_width() - 14.0, 132.0), Sense::hover());
                                crate::ui::widgets::paint_well_icon(ui.painter(), well, 18.0, 26.0, icon);
                                ui.add_space(10.0);
                                ui.label(RichText::new(head).family(semibold()).color(ink()));
                                ui.label(RichText::new(hint).size(12.5).color(muted()));
                                if !searching && !trash && self.nav != Nav::Archive {
                                    ui.add_space(8.0);
                                    if primary_icon_button(ui, Icon::Plus, t!("New item", "Nuovo elemento")).clicked() {
                                        new_item = true;
                                    }
                                }
                            });
                        }
                        for item in &items {
                            let selected = selected_id.as_deref() == Some(&item.id);
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
                            resp.widget_info(|| {
                                egui::WidgetInfo::selected(egui::Role::Button, true, selected, &item.title)
                            });
                            if (selected && (moved || reveal)) || resp.gained_focus() {
                                resp.scroll_to_me(None);
                            }
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            let p = ui.painter();
                            let rect = rect.shrink2(Vec2::new(4.0, 0.0));
                            let state = if selected {
                                RowState::Selected
                            } else if resp.hovered() {
                                RowState::Hovered
                            } else {
                                RowState::Rest
                            };
                            paint_row_card(p, rect, state);
                            if resp.has_focus() {
                                p.rect_stroke(
                                    rect,
                                    crate::ui::widgets::ROW_RADIUS,
                                    Stroke::new(2.0, focus_color()),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let tile = egui::Rect::from_min_size(rect.min + Vec2::new(11.0, 11.0), Vec2::splat(38.0));
                            paint_icon(p, tile, item.category, &item.title);
                            let tx = tile.right() + 12.0;
                            // what the end of the row says: a problem first, else that it is a favourite
                            let has_issue = flagged.contains(&item.id);
                            let mark = egui::pos2(rect.right() - 22.0, rect.center().y);
                            if has_issue {
                                let color = if critical.contains(&item.id) {
                                    pal().danger
                                } else {
                                    pal().warn
                                };
                                Icon::ShieldAlert.paint(p, mark, 18.0, color);
                            } else if item.favorite {
                                Icon::Star.paint(p, mark, 15.0, pal().warn);
                            }
                            let max_w = rect.right() - tx - if has_issue || item.favorite { 42.0 } else { 14.0 };
                            text_clipped(
                                p,
                                egui::pos2(tx, rect.top() + 21.0),
                                Align2::LEFT_CENTER,
                                &item.title,
                                FontId::new(14.5, if selected { semibold() } else { medium() }),
                                ink(),
                                max_w,
                            );
                            let mut sub = item.subtitle();
                            if show_vault {
                                let v = vault_names.get(&item.vault).cloned().unwrap_or_default();
                                sub = if sub.is_empty() { v } else { format!("{sub} · {v}") };
                            }
                            text_clipped(
                                p,
                                egui::pos2(tx, rect.top() + 40.0),
                                Align2::LEFT_CENTER,
                                &sub,
                                FontId::proportional(12.5),
                                muted(),
                                max_w,
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                clicked = Some(item.id.clone());
                            }
                        }
                    });
            });
        if new_item {
            self.show_new_item = true;
        }
        if let Some(id) = clicked
            && self.leave_draft()
        {
            self.selected = Some(id);
        }
    }
}
