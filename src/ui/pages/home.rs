//! Home: where things stand (the item count, the security score) and the way into everything else (the items changed
//! last, the categories).

use super::home_facts::{plural, quick_copy};
use super::home_list::{Action, activity};
use super::home_overview::overview;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::state::Nav;
use crate::ui::theme::{ink, medium, muted, pal, semibold};
use crate::ui::widgets::{
    CARD_RADIUS, card_frame, focus_color, paint_category_tile, primary_icon_button, tonal_button,
};
use eframe::egui::{self, Align2, FontId, Margin, RichText, Sense, Stroke, StrokeKind, Vec2};

impl App {
    pub(in crate::ui) fn home_page(&mut self, ui: &mut egui::Ui) {
        let Some(f) = self.home_facts() else { return };
        let mut go: Option<Nav> = None;
        let mut open: Option<String> = None;
        let mut copy: Option<(String, &'static str)> = None;
        let mut new_item = false;
        let mut favorite = None;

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
                ui.horizontal(|ui| {
                    let greeting = tf!("Hi, {}", "Ciao, {}", f.name);
                    let width = (ui.available_width() - 320.0).max(120.0);
                    let (rect, heading) = ui.allocate_exact_size(Vec2::new(width,40.0), Sense::hover());
                    heading.widget_info(||egui::WidgetInfo::labeled(egui::Role::Heading,true,&greeting));
                    paint::text_clipped(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, &greeting, FontId::new(29.0, semibold()), ink(), width);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (label, icon) = match self.device_loc {
                            Some(crate::vault::Location::File) => (t!("Key in plaintext", "Chiave in chiaro"), Icon::ShieldAlert),
                            Some(crate::vault::Location::Keystore) => (t!("System keychain", "Portachiavi di sistema"), Icon::Key),
                            None => (t!("Manual Secret Key", "Secret Key manuale"), Icon::Key)
                        };
                        if tonal_button(ui, Some(icon), label).on_hover_text(t!("Manage local protection", "Gestisci la protezione locale")).clicked() {
                            go = Some(Nav::Settings);
                        }
                    });
                });
                if self.device_loc == Some(crate::vault::Location::File) {
                    ui.label(RichText::new(t!(
                        "A legacy key file is still present. Save the key separately, then choose Forget in Settings.",
                        "La vecchia chiave è ancora in chiaro. Salvala separatamente, poi scegli Dimentica in Impostazioni."
                    )).color(pal().warn));
                }
                ui.add_space(12.0);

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

                if let Some(nav)=overview(ui,&f,&self.brand.symbol){go=Some(nav);}
                ui.add_space(14.0);
                match activity(ui,&f.recent,&mut self.home_favorites){
                    Some(Action::SeeAll)=>go=Some(if self.home_favorites{Nav::Favorites}else{Nav::All}),
                    Some(Action::Open(id))=>open=Some(id),
                    Some(Action::Copy(id,what))=>copy=Some((id,what)),
                    Some(Action::Favorite(id))=>favorite=Some(id),
                    None=>{}
                }

                // --- quick access --------------------------------------------------------------------------
                ui.add_space(24.0);
                ui.label(
                    RichText::new(t!("Quick access", "Accesso rapido"))
                        .size(17.0)
                        .family(semibold())
                        .color(ink()),
                );
                ui.add_space(10.0);
                let cols = if ui.available_width()<600.0 {2} else if ui.available_width() < 760.0 || f.cats.len() <= 6 {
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
                                p.rect_stroke(rect, CARD_RADIUS, Stroke::new(2.0, focus_color()), StrokeKind::Inside);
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

        if let Some(id) = favorite
            && let Some(item) = self.item_mut(&id)
        {
            item.favorite = !item.favorite;
            self.save();
        }
        if new_item {
            self.show_new_item = true;
        }
        if let Some(nav) = go
            && self.leave_draft()
        {
            self.search.clear();
            self.nav = nav;
            self.selected = None;
        }
        if let Some(id) = open
            && self.leave_draft()
        {
            self.search.clear();
            self.nav = Nav::All;
            self.selected = Some(id);
        }
        if let Some((id, what)) = copy
            && let Some(value) = self
                .item(&id)
                .and_then(quick_copy)
                .map(|(_, _, v)| zeroize::Zeroizing::new(v.to_string()))
        {
            let ctx = ui.ctx().clone();
            self.copy(&ctx, &value, what);
        }
    }
}
