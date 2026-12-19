//! Security overview: the score, the three numbers that matter, and what to fix.

use super::breach_check::{BreachAction, breach_card};
use super::page_title;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::state::Nav;
use crate::ui::theme::{good, ink, medium, muted, pal, semibold};
use crate::ui::widgets::{
    CARD_RADIUS, ROW_RADIUS, RowState, Tone, card_frame, item_icon, paint_card, paint_row_card, paint_score_ring,
    paint_well,
};
use crate::vault::Category;
use crate::watchtower::{self, Issue, Report};
use eframe::egui::{self, Align2, Color32, FontId, Margin, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::{HashMap, HashSet};

const TILE_H: f32 = 148.0;
const GAP: f32 = 16.0;
const RADIUS: f32 = CARD_RADIUS as f32;
/// Room between the score tile's edge and the well inside it.
const INSET: f32 = 12.0;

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

/// One of the three figures beside the score.
struct Stat<'a> {
    icon: Icon,
    tone: Tone,
    label: &'a str,
    value: String,
    caption: &'a str,
}

/// One figure in its column of the facts card: what it counts on a tinted chip, the number, and what it means.
fn stat_cell(p: &egui::Painter, rect: egui::Rect, s: &Stat<'_>) {
    let x = rect.left() + 20.0;
    let room = rect.width() - 32.0;
    let (fg, bg) = s.tone.colors();
    let chip = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 20.0), Vec2::splat(30.0));
    p.rect_filled(chip, 15.0, bg);
    s.icon.paint(p, chip.center(), 15.0, fg);
    let label_at = egui::pos2(chip.right() + 10.0, chip.center().y);
    let label_font = FontId::new(13.5, semibold());
    paint::text_clipped(
        p,
        label_at,
        Align2::LEFT_CENTER,
        s.label,
        label_font,
        muted(),
        room - 40.0,
    );
    let value_at = egui::pos2(x, rect.center().y + 12.0);
    let value_font = FontId::new(24.0, semibold());
    paint::text_clipped(p, value_at, Align2::LEFT_CENTER, &s.value, value_font, ink(), room);
    let caption_at = egui::pos2(x, rect.bottom() - 26.0);
    let caption_font = FontId::proportional(12.5);
    paint::text_clipped(
        p,
        caption_at,
        Align2::LEFT_CENTER,
        s.caption,
        caption_font,
        muted(),
        room,
    );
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

/// The score on its ringed chip inside a well, and the three figures on a card beside it (under it on a narrow window).
fn score_row(ui: &mut egui::Ui, report: &Report, figures: &Figures) {
    let width = ui.available_width();
    let (hero, rest) = if width < 640.0 {
        let (a, _) = ui.allocate_exact_size(Vec2::new(width, TILE_H), Sense::hover());
        ui.add_space(GAP);
        let (b, _) = ui.allocate_exact_size(Vec2::new(width, TILE_H), Sense::hover());
        (a, b)
    } else {
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, TILE_H), Sense::hover());
        let hero = egui::Rect::from_min_size(row.min, Vec2::new(((width - GAP) * 0.4).round(), TILE_H));
        let rest = egui::Rect::from_min_max(egui::pos2(hero.right() + GAP, row.top()), row.max);
        (hero, rest)
    };
    let p = ui.painter();
    paint_card(p, hero, RADIUS, false);
    let side = hero.height() - 2.0 * INSET;
    let well = egui::Rect::from_min_size(hero.min + Vec2::splat(INSET), Vec2::splat(side));
    let chip = (side * 0.34).round();
    paint_well(p, well, ROW_RADIUS, well.center(), chip);
    paint_score_ring(p, well.center(), chip * 2.0, report.score);
    let tx = well.right() + 22.0;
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
    let strength = watchtower::score_strength(report.score);
    line(-22.0, strength.label(), FontId::new(24.0, semibold()), ink());
    let counted = tf!("Score across {} passwords", "Punteggio su {} password", report.counted);
    line(10.0, &counted, FontId::proportional(13.5), muted());

    // the three figures share one card, a column each: facts beside the score, not three scores of their own
    paint_card(p, rest, RADIUS, false);
    let column = (rest.width() / 3.0).floor();
    for (n, stat) in stats(figures).iter().enumerate() {
        let at = egui::pos2(rest.left() + n as f32 * column, rest.top());
        if n > 0 {
            p.vline(at.x, rest.y_range().shrink(20.0), Stroke::new(1.0, pal().line));
        }
        stat_cell(p, egui::Rect::from_min_size(at, Vec2::new(column, rest.height())), stat);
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
        paint_row_card(p, rect.shrink2(Vec2::new(0.0, 2.0)), RowState::Hovered);
    }
    if resp.has_focus() {
        let ring = Stroke::new(2.0, pal().accent);
        p.rect_stroke(rect.shrink2(Vec2::new(0.0, 2.0)), ROW_RADIUS, ring, StrokeKind::Inside);
    }
    let (fg, bg) = issue_tone(issue).colors();
    let tile = egui::Rect::from_min_size(rect.min + Vec2::new(12.0, 15.0), Vec2::splat(40.0));
    p.rect_filled(tile, 20.0, bg);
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
                score_row(ui, &report, &figures);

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
