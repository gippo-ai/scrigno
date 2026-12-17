//! Middle column: the items of the current destination, as rows on the backdrop. The selected row is filled with the
//! brand blue; a star on a row's tile marks a favourite, and a shield at its end an item with a problem.

use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::paint::text_clipped;
use crate::ui::state::{Nav, Sort};
use crate::ui::theme::{SELECTED, ink, medium, muted, pal, semibold};
use crate::ui::widgets::{combo_box, focus_color, paint_icon, primary_icon_button};
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Margin, RichText, Sense, Vec2};

const ROW: f32 = 70.0;

impl App {
    pub(super) fn item_list(&mut self, ui: &mut egui::Ui) {
        let flagged = self.flagged_ids();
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
        let mut new_item = false;
        let sort = &mut self.sort;
        egui::Panel::left("list")
            .exact_size(list_w)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 24,
                right: 6,
                top: 2,
                bottom: 0,
            }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let narrow = ui.available_width() < 335.0;
                    let width = (ui.available_width() - if narrow { 104.0 } else { 124.0 }).max(60.0);
                    let count = items.len().to_string();
                    let font = FontId::new(if narrow { 15.0 } else { 17.0 }, semibold());
                    let count_width = ui
                        .painter()
                        .layout_no_wrap(count.clone(), FontId::proportional(13.0), muted())
                        .size()
                        .x;
                    let (rect, label) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::hover());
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
                        start + Vec2::new(used + 7.0, 0.0),
                        Align2::LEFT_CENTER,
                        count,
                        FontId::proportional(13.0),
                        muted(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                ui.add_space(4.0);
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
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if items.is_empty() {
                            ui.add_space(56.0);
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
                                icon.art(
                                    ui.painter(),
                                    ui.cursor().min + Vec2::new(ui.available_width() / 2.0, 16.0),
                                    32.0,
                                    false,
                                );
                                ui.add_space(40.0);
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
                            if selected {
                                p.rect_filled(rect, 14.0, SELECTED);
                            } else if resp.hovered() {
                                p.rect_filled(rect, 14.0, pal().panel);
                            }
                            if resp.has_focus() {
                                p.rect_stroke(
                                    rect,
                                    14.0,
                                    egui::Stroke::new(2.0, if selected { Color32::WHITE } else { focus_color() }),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let (title_c, sub_c) = if selected {
                                (Color32::WHITE, Color32::from_white_alpha(230))
                            } else {
                                (ink(), muted())
                            };
                            let tile = egui::Rect::from_min_size(rect.min + Vec2::new(12.0, 12.0), Vec2::splat(46.0));
                            paint_icon(p, tile, item.category, &item.title);
                            if selected {
                                // a tile of the same blue as the row keeps its edge
                                p.rect_stroke(
                                    tile,
                                    14.0,
                                    egui::Stroke::new(1.5, Color32::from_white_alpha(150)),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            if item.favorite {
                                let c = tile.right_top() + Vec2::new(-1.0, 1.0);
                                p.circle_filled(c, 9.0, if selected { Color32::WHITE } else { pal().panel });
                                Icon::Star.paint(p, c, 12.0, if selected { SELECTED } else { pal().warn });
                            }
                            let tx = tile.right() + 14.0;
                            let has_issue = flagged.contains(&item.id);
                            let max_w = rect.right() - tx - if has_issue { 44.0 } else { 16.0 };
                            text_clipped(
                                p,
                                egui::pos2(tx, rect.top() + 25.0),
                                Align2::LEFT_CENTER,
                                &item.title,
                                FontId::new(15.0, medium()),
                                title_c,
                                max_w,
                            );
                            let mut sub = item.subtitle();
                            if show_vault {
                                let v = vault_names.get(&item.vault).cloned().unwrap_or_default();
                                sub = if sub.is_empty() { v } else { format!("{sub} · {v}") };
                            }
                            text_clipped(
                                p,
                                egui::pos2(tx, rect.top() + 46.0),
                                Align2::LEFT_CENTER,
                                &sub,
                                FontId::proportional(12.5),
                                sub_c,
                                max_w,
                            );
                            if has_issue {
                                let c = egui::pos2(rect.right() - 24.0, rect.center().y);
                                Icon::ShieldAlert.paint(p, c, 19.0, if selected { Color32::WHITE } else { pal().warn });
                            }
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
