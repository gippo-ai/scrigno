//! Security overview: the score, the three numbers that matter, and what to fix.

use super::breach_check::{BreachAction, breach_card};
use super::page_title;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::state::Nav;
use crate::ui::theme::{good, ink, medium, muted, pal, semibold};
use crate::ui::widgets::{PANEL_RADIUS, Tone, card_frame, item_icon, paint_hero_tile, paint_score_ring};
use crate::vault::Category;
use crate::watchtower::{self, Issue, Report};
use eframe::egui::{self, Align2, Color32, FontId, Margin, RichText, Sense, Shadow, Stroke, StrokeKind, Vec2};
use std::collections::{HashMap, HashSet};

const TILE_H: f32 = 190.0;
const GAP: f32 = 16.0;

fn issue_icon(i: Issue) -> Icon {
    match i {
        Issue::Breached => Icon::ShieldAlert,
        Issue::Weak => Icon::LockKeyhole,
        Issue::Reused => Icon::Copy,
        Issue::Unsecured => Icon::Unlock,
        Issue::Expiring | Issue::Expired => Icon::Clock,
        Issue::WeakSshKey => Icon::Key,
    }
}

fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_lowercase().chain(chars).collect())
        .unwrap_or_default()
}

fn issue_tone(i: Issue) -> Tone {
    match i {
        Issue::Breached | Issue::Expired => Tone::Danger,
        _ => Tone::Warn,
    }
}

/// The figures shown beside the score.
struct Figures {
    /// Passwords found in the breach list, if a check has run.
    breached: Option<usize>,
    weak: usize,
    logins: usize,
    with_otp: usize,
}

/// One of the three numbers beside the score.
struct Stat<'a> {
    icon: Icon,
    tone: Tone,
    label: &'a str,
    value: String,
    caption: &'a str,
}

fn stat_tile(ui: &mut egui::Ui, rect: egui::Rect, s: &Stat<'_>) {
    let p = ui.painter();
    let shadow = Shadow {
        offset: [0, 12],
        blur: 30,
        spread: 0,
        color: pal().shadow,
    };
    p.add(shadow.as_shape(rect, PANEL_RADIUS));
    let edge = Stroke::new(1.0, pal().glass_edge);
    p.rect(rect, PANEL_RADIUS, pal().glass, edge, StrokeKind::Inside);
    let x = rect.left() + 20.0;
    let label_font = FontId::new(13.5, semibold());
    p.text(
        egui::pos2(x, rect.top() + 36.0),
        Align2::LEFT_CENTER,
        s.label,
        label_font,
        muted(),
    );
    let value_size = if s.value.chars().count() > 4 { 28.0 } else { 40.0 };
    let value_font = FontId::new(value_size, crate::ui::theme::bold());
    p.text(
        egui::pos2(x, rect.top() + 92.0),
        Align2::LEFT_CENTER,
        &s.value,
        value_font,
        ink(),
    );
    let caption_at = egui::pos2(x, rect.bottom() - 30.0);
    let caption_font = FontId::proportional(12.5);
    paint::text_clipped(
        p,
        caption_at,
        Align2::LEFT_CENTER,
        s.caption,
        caption_font,
        muted(),
        rect.width() - 40.0,
    );
    let (fg, bg) = s.tone.colors();
    let chip = egui::Rect::from_center_size(egui::pos2(rect.right() - 34.0, rect.top() + 36.0), Vec2::splat(32.0));
    p.rect_filled(chip, 16.0, bg);
    s.icon.paint(p, chip.center(), 16.0, fg);
}

fn stats(f: &Figures) -> [Stat<'static>; 3] {
    let breach = match f.breached {
        Some(0) => Stat {
            icon: Icon::CircleCheck,
            tone: Tone::Ok,
            label: t!("Breaches", "Violazioni"),
            value: "0".into(),
            caption: t!("No leaked passwords", "Nessuna password trapelata"),
        },
        Some(n) => Stat {
            icon: Icon::ShieldAlert,
            tone: Tone::Danger,
            label: t!("Breaches", "Violazioni"),
            value: n.to_string(),
            caption: t!("passwords in known lists", "password in elenchi noti"),
        },
        None => Stat {
            icon: Icon::ShieldAlert,
            tone: Tone::Neutral,
            label: t!("Breaches", "Violazioni"),
            value: "—".into(),
            caption: t!("Not checked yet", "Non ancora controllate"),
        },
    };
    let weak = Stat {
        icon: if f.weak == 0 {
            Icon::CircleCheck
        } else {
            Icon::CircleAlert
        },
        tone: if f.weak == 0 { Tone::Ok } else { Tone::Warn },
        label: t!("Weak", "Deboli"),
        value: f.weak.to_string(),
        caption: if f.weak == 0 {
            t!("None to strengthen", "Nessuna da rafforzare")
        } else {
            t!("to strengthen now", "da rafforzare subito")
        },
    };
    let all_otp = f.logins > 0 && f.with_otp == f.logins;
    let otp = Stat {
        icon: Icon::Timer,
        tone: if all_otp { Tone::Ok } else { Tone::Neutral },
        label: t!("2FA on", "2FA attiva"),
        value: format!("{}/{}", f.with_otp, f.logins),
        caption: if all_otp {
            t!("all logins", "tutti i login")
        } else {
            t!("logins with 2FA", "login con 2FA")
        },
    };
    [breach, weak, otp]
}

/// The score on the brand tile, and the three numbers beside it (under it on a narrow window).
fn score_row(ui: &mut egui::Ui, report: &Report, figures: &Figures, mark: (egui::TextureId, Vec2)) {
    let width = ui.available_width();
    let (hero, rest, tile_h) = if width < 860.0 {
        let (a, _) = ui.allocate_exact_size(Vec2::new(width, 168.0), Sense::hover());
        ui.add_space(GAP);
        let (b, _) = ui.allocate_exact_size(Vec2::new(width, 150.0), Sense::hover());
        (a, b, 150.0)
    } else {
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, TILE_H), Sense::hover());
        let hero = egui::Rect::from_min_size(row.min, Vec2::new(((width - GAP) * 0.42).round(), TILE_H));
        let rest = egui::Rect::from_min_max(egui::pos2(hero.right() + GAP, row.top()), row.max);
        (hero, rest, TILE_H)
    };
    let p = ui.painter();
    let mark_at = egui::pos2(hero.right() - 70.0, hero.center().y + 4.0);
    paint_hero_tile(
        p,
        hero,
        Some((mark.0, egui::Rect::from_center_size(mark_at, mark.1 * 0.52), 26)),
    );
    let ring_at = egui::pos2(hero.left() + 26.0 + 64.0, hero.center().y);
    let track = Color32::from_white_alpha(46);
    paint_score_ring(p, ring_at, 128.0, report.score, true, track, Color32::WHITE);
    let tx = hero.left() + 26.0 + 128.0 + 22.0;
    let tw = hero.right() - tx - 18.0;
    let line = |dy: f32, text: &str, font: FontId, color: Color32| {
        paint::text_clipped(
            p,
            egui::pos2(tx, hero.center().y + dy),
            Align2::LEFT_CENTER,
            text,
            font,
            color,
            tw,
        );
    };
    line(
        -34.0,
        t!("Score", "Punteggio"),
        FontId::new(13.5, medium()),
        Color32::from_white_alpha(220),
    );
    let strength = watchtower::score_strength(report.score);
    line(-6.0, strength.label(), FontId::new(24.0, semibold()), Color32::WHITE);
    let counted = tf!("across {} passwords", "su {} password", report.counted);
    line(
        24.0,
        &counted,
        FontId::proportional(13.0),
        Color32::from_white_alpha(215),
    );

    let tile_w = ((rest.width() - 2.0 * 14.0) / 3.0).floor();
    for (n, stat) in stats(figures).iter().enumerate() {
        let at = egui::pos2(rest.left() + n as f32 * (tile_w + 14.0), rest.top());
        stat_tile(ui, egui::Rect::from_min_size(at, Vec2::new(tile_w, tile_h)), stat);
    }
}

/// One problem as a row that opens in place to list its items. Returns the item the person clicked, if any.
fn issue_row(
    ui: &mut egui::Ui,
    issue: Issue,
    ids: &[String],
    titles: &HashMap<&str, (&str, Category)>,
) -> Option<String> {
    let key = ui.scope_id().with(("issue", issue));
    let open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 70.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, issue.title()));
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 13.0, pal().raised);
    }
    if resp.has_focus() {
        p.rect_stroke(rect, 13.0, Stroke::new(2.0, pal().accent), StrokeKind::Inside);
    }
    let (fg, bg) = issue_tone(issue).colors();
    let tile = egui::Rect::from_min_size(rect.min + Vec2::new(12.0, 15.0), Vec2::splat(40.0));
    p.rect_filled(tile, 12.0, bg);
    issue_icon(issue).paint(p, tile.center(), 19.0, fg);
    let tx = tile.right() + 14.0;
    let max_w = rect.right() - tx - 110.0;
    let title_at = egui::pos2(tx, rect.top() + 25.0);
    paint::text_clipped(
        p,
        title_at,
        Align2::LEFT_CENTER,
        issue.title(),
        FontId::new(14.5, medium()),
        ink(),
        max_w,
    );
    let help_at = egui::pos2(tx, rect.top() + 46.0);
    paint::text_clipped(
        p,
        help_at,
        Align2::LEFT_CENTER,
        issue.help(),
        FontId::proportional(12.5),
        muted(),
        max_w,
    );
    // an item can be flagged twice for the same problem (two reused fields): list and count it once
    let mut seen = HashSet::new();
    let unique: Vec<&String> = ids.iter().filter(|id| seen.insert(id.as_str())).collect();
    let galley = p.layout_no_wrap(unique.len().to_string(), FontId::new(12.5, semibold()), fg);
    let badge_at = egui::pos2(rect.right() - 62.0, rect.center().y);
    let badge = egui::Rect::from_center_size(badge_at, galley.size() + Vec2::new(18.0, 8.0));
    p.rect_filled(badge, badge.height() / 2.0, bg);
    p.galley(badge.center() - galley.size() / 2.0, galley, fg);
    let chevron = if open { Icon::ChevronDown } else { Icon::ChevronRight };
    chevron.paint(p, egui::pos2(rect.right() - 24.0, rect.center().y), 18.0, muted());
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        ui.data_mut(|d| d.insert_temp(key, !open));
    }
    if !open {
        return None;
    }
    let mut picked = None;
    for id in unique {
        let Some((title, cat)) = titles.get(id.as_str()) else {
            continue;
        };
        ui.horizontal(|ui| {
            ui.add_space(66.0);
            item_icon(ui, *cat, title, 26.0);
            if ui.link(RichText::new(*title).color(pal().accent_text)).clicked() {
                picked = Some(id.clone());
            }
        });
        ui.add_space(2.0);
    }
    ui.add_space(8.0);
    picked
}

impl App {
    pub(in crate::ui) fn watchtower_page(&mut self, ui: &mut egui::Ui) {
        let review = self.review();
        let breach_state = match &self.breach_result {
            Some(Ok(r)) => Some((
                true,
                tf!(
                    "Checked {} passwords on {}: {} found in the list",
                    "Controllate {} password il {}: {} trovate nell'elenco",
                    r.checked,
                    crate::time::fmt_time(r.at),
                    r.hits.len()
                ),
            )),
            Some(Err(e)) => Some((false, e.clone())),
            None => None,
        };
        let breached = match &self.breach_result {
            Some(Ok(r)) => Some(r.hits.len()),
            _ => None,
        };
        let running = self.breach_rx.is_some();
        let mark = (self.brand.watermark.id(), self.brand.watermark.size);
        let Some(d) = self.data() else { return };
        let Some(report) = review else { return };
        let mut path = d.settings.breach_file.clone();
        let titles: HashMap<&str, (&str, Category)> = d
            .items
            .iter()
            .map(|i| (i.id.as_str(), (i.title.as_str(), i.category)))
            .collect();
        let active_logins = || {
            d.items
                .iter()
                .filter(|i| i.is_active() && i.category == Category::Login)
        };
        let figures = Figures {
            breached,
            weak: report
                .by_issue
                .iter()
                .find(|(i, _)| *i == Issue::Weak)
                .map_or(0, |(_, v)| v.len()),
            logins: active_logins().count(),
            with_otp: active_logins().filter(|i| !i.otp.is_empty()).count(),
        };
        let mut open_item = None;
        let mut breach = BreachAction::default();

        egui::ScrollArea::vertical()
            .id_salt("wt")
            .content_margin(Margin {
                left: 0,
                right: 0,
                top: 0,
                bottom: 28,
            })
            .auto_shrink([false, false])
            .show(ui, |ui| {
                page_title(
                    ui,
                    t!("Security", "Sicurezza"),
                    t!(
                        "The score and problems of your passwords and keys, worked out on your computer.",
                        "Punteggio e problemi delle tue password e delle tue chiavi, calcolati sul tuo computer."
                    ),
                );
                score_row(ui, &report, &figures, mark);

                ui.add_space(28.0);
                ui.label(
                    RichText::new(t!("Recommendations", "Raccomandazioni"))
                        .size(17.0)
                        .family(semibold())
                        .color(ink()),
                );
                ui.add_space(10.0);
                let flagged = report.by_issue.iter().filter(|(_, ids)| !ids.is_empty());
                if flagged.clone().next().is_none() {
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            Icon::CircleCheck.show(ui, 20.0, good());
                            let text = RichText::new(t!("There is nothing to fix.", "Non c'è niente da sistemare."));
                            ui.label(text.size(15.0).family(semibold()).color(ink()));
                        });
                    });
                } else {
                    card_frame().inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (issue, ids) in flagged {
                            if let Some(id) = issue_row(ui, *issue, ids, &titles) {
                                open_item = Some(id);
                            }
                        }
                    });
                }
                // titles start with a capital in a heading; here they run on in a sentence (acronyms such as SSH stay)
                let clean: Vec<String> = report
                    .by_issue
                    .iter()
                    .filter(|(_, ids)| ids.is_empty())
                    // no breach check has run: that is "not checked", not "no problem"
                    .filter(|(i, _)| *i != Issue::Breached || figures.breached.is_some())
                    .map(|(i, _)| lower_first(i.title()))
                    .collect();
                if !clean.is_empty() {
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        Icon::CircleCheck.show(ui, 16.0, good());
                        let text = tf!("No problems with: {}.", "Nessun problema su: {}.", clean.join(", "));
                        ui.label(RichText::new(text).size(13.0).color(muted()));
                    });
                }

                ui.add_space(24.0);
                breach = breach_card(ui, &mut path, running, breach_state.as_ref());
            });
        if let Some(id) = open_item {
            self.nav = Nav::All;
            self.selected = Some(id);
        }
        if let Some(p) = breach.path {
            if let Some(s) = self.session.as_mut() {
                s.data.settings.breach_file = p;
            }
            // the result belongs to the old list
            self.clear_breach();
        }
        // one save when the person is done typing, not one per key (each save rewrites the vault file)
        if breach.save || breach.run {
            self.save();
        }
        if breach.run {
            self.start_breach_check();
        }
    }
}
