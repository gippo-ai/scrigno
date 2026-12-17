//! Top bar of the main screen: search over the list column, and on the right the generator, the security status,
//! the lock button and the account menu (settings, archive, trash).

use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::paint::{self, CTA};
use crate::ui::state::{GenTarget, Nav};
use crate::ui::theme::{ink, muted, pal, semibold};
use crate::ui::widgets::{focus_color, icon_button, icon_button_badged, search_field, shortcut, tonal_button};
use eframe::egui::{self, Align, Color32, CursorIcon, FontId, Layout, Margin, Sense, Stroke, StrokeKind, Vec2};

/// The round button with the account's initial: it opens the account menu.
fn account_button(ui: &mut egui::Ui, name: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, account_tip()));
    let p = ui.painter();
    paint::gradient_rrect(p, rect, 20.0, 135.0, &CTA);
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        name.chars().next().unwrap_or('?').to_uppercase().to_string(),
        FontId::new(16.0, semibold()),
        Color32::WHITE,
    );
    if resp.hovered() {
        p.rect_stroke(
            rect.expand(2.0),
            22.0,
            Stroke::new(2.0, pal().accent.gamma_multiply(0.45)),
            StrokeKind::Outside,
        );
    }
    if resp.has_focus() {
        p.rect_stroke(
            rect.expand(3.0),
            23.0,
            Stroke::new(2.0, focus_color()),
            StrokeKind::Outside,
        );
    }
    resp.on_hover_text(account_tip())
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn account_tip() -> &'static str {
    t!("Account and settings", "Account e impostazioni")
}

/// A count for the end of a menu row: nothing at all when there is nothing.
fn count_text(n: usize) -> String {
    if n == 0 { String::new() } else { n.to_string() }
}

/// One row of the account menu. `tail` is a count or a shortcut, shown at the end.
fn menu_row(ui: &mut egui::Ui, icon: Icon, label: &str, tail: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(230.0), 38.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MenuItem, true, label));
    let p = ui.painter();
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(rect, 10.0, pal().raised_hover);
    }
    icon.paint(p, egui::pos2(rect.left() + 20.0, rect.center().y), 17.0, muted());
    p.text(
        egui::pos2(rect.left() + 40.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        ink(),
    );
    if !tail.is_empty() {
        p.text(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            tail,
            FontId::proportional(12.5),
            muted(),
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl App {
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        let (name, archived, trashed) = self
            .data()
            .map(|d| {
                (
                    d.account_name.clone(),
                    d.items.iter().filter(|i| i.archived && i.trashed_at.is_none()).count(),
                    d.items.iter().filter(|i| i.trashed_at.is_some()).count(),
                )
            })
            .unwrap_or_default();
        let autolock = self.data().and_then(|d| d.settings.autolock_secs());
        let flagged = self.flagged_ids().len();
        let list_w = super::list_width(ui.available_width());
        let page = matches!(self.nav, Nav::Home | Nav::Watchtower | Nav::Settings | Nav::SshAgent);
        let margin = if page { 28 } else { 24 };
        let available = ui.available_width();
        let search_width = if page {
            (available * 0.43).clamp(270.0, 460.0)
        } else {
            list_w - 30.0
        };
        let mut go: Option<Nav> = None;
        let mut lock = false;
        egui::Panel::top("toolbar")
            .exact_size(84.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin {
                left: margin,
                right: 28,
                top: 22,
                bottom: 8,
            }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let r = search_field(
                        ui,
                        &mut self.search,
                        t!("Search Scrigno", "Cerca in Scrigno"),
                        search_width,
                    );
                    if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) && self.draft.is_none() {
                        r.surrender_focus();
                    }
                    if self.focus_search {
                        r.request_focus();
                        self.focus_search = false;
                    }
                    // typing in the search box from a page goes to the list of results
                    if r.changed()
                        && !matches!(
                            self.nav,
                            Nav::All
                                | Nav::Favorites
                                | Nav::Vault(_)
                                | Nav::Category(_)
                                | Nav::Tag(_)
                                | Nav::Archive
                                | Nav::Trash
                        )
                    {
                        self.nav = Nav::All;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let account = account_button(ui, &name);
                        let mut menu = egui::Popup::menu(&account)
                            .align(egui::RectAlign::BOTTOM_END)
                            .width(250.0);
                        if self.shot.as_ref().is_some_and(|s| s.open_menu) {
                            menu = menu.open_memory(egui::SetOpenCommand::Bool(true));
                        }
                        menu.show(|ui| {
                            ui.set_min_width(250.0);
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(&name).family(semibold()).color(ink()));
                            ui.label(
                                egui::RichText::new(t!("Local account", "Account locale"))
                                    .size(12.0)
                                    .color(muted()),
                            );
                            ui.add_space(4.0);
                            ui.separator();
                            if menu_row(ui, Icon::Settings, t!("Settings", "Impostazioni"), &shortcut("⌘,")) {
                                go = Some(Nav::Settings);
                            }
                            if menu_row(ui, Icon::Archive, t!("Archived", "Archiviati"), &count_text(archived)) {
                                go = Some(Nav::Archive);
                            }
                            if menu_row(
                                ui,
                                Icon::Trash,
                                t!("Recently deleted", "Eliminati di recente"),
                                &count_text(trashed),
                            ) {
                                go = Some(Nav::Trash);
                            }
                            ui.separator();
                            if menu_row(ui, Icon::Lock, t!("Lock Scrigno", "Blocca Scrigno"), &shortcut("⌘⇧L")) {
                                lock = true;
                            }
                        });
                        let lock_tip = shortcut(t!("Lock Scrigno (⌘⇧L)", "Blocca Scrigno (⌘⇧L)"));
                        let lock_button = if ui.available_width() >= 320.0 {
                            tonal_button(ui, Some(Icon::Lock), t!("Lock", "Blocca")).on_hover_text(lock_tip)
                        } else {
                            icon_button(ui, Icon::Lock, &lock_tip)
                        };
                        lock = lock || lock_button.clicked();
                        let (icon, tip) = if flagged > 0 {
                            let tip = tf!("Security: {flagged} to review", "Sicurezza: {flagged} da controllare");
                            (Icon::ShieldAlert, tip)
                        } else {
                            let tip = t!("Security: no problems found", "Sicurezza: nessun problema rilevato");
                            (Icon::ShieldCheck, tip.to_string())
                        };
                        if icon_button_badged(ui, icon, &tip, flagged > 0).clicked() {
                            go = Some(Nav::Watchtower);
                        }
                        if icon_button(ui, Icon::Dices, t!("Password generator", "Generatore di password")).clicked() {
                            self.gen_open = true;
                            self.gen_target = GenTarget::None;
                            self.regenerate();
                        }
                        if ui.available_width() >= 196.0 {
                            let text = match autolock {
                                Some(0) => t!("Immediate lock", "Blocco immediato").into(),
                                Some(secs) if secs < 60 => tf!("Auto-lock · {secs} s", "Blocco · {secs} s"),
                                Some(secs) => tf!("Auto-lock · {} min", "Blocco · {} min", secs / 60),
                                None => t!("Auto-lock off", "Blocco disattivato").into(),
                            };
                            if tonal_button(ui, Some(Icon::Timer), &text)
                                .on_hover_text(t!("Auto-lock settings", "Impostazioni blocco automatico"))
                                .clicked()
                            {
                                self.settings_tab = crate::ui::state::SettingsTab::Protection;
                                go = Some(Nav::Settings);
                            }
                        }
                    });
                });
            });
        if let Some(nav) = go
            && self.leave_draft()
        {
            self.nav = nav;
            self.selected = None;
        }
        if lock {
            self.lock();
        }
    }
}
