//! What is in the quick search's window, and the keys it answers to. It shows names, never a secret.

use super::find::{self, What};
use super::{Said, Search};
use crate::ui::icons::Icon;
use crate::ui::paint;
use crate::ui::theme::{ink, medium, muted, pal, semibold};
use crate::ui::widgets::{RowState, paint_icon, paint_row_card, shortcut};
use crate::vault::Item;
use eframe::egui::{self, Align2, FontId, Key, Margin, Modifiers, Rect, RichText, Sense, TextEdit, Vec2};

/// How many items are in sight; the arrows go on to the others.
const ROWS: usize = 6;
const FIELD: f32 = 62.0;
const ROW: f32 = 56.0;
const KEYS: f32 = 44.0;
const SIDE: f32 = 14.0;

pub(in crate::ui) const SIZE: Vec2 = Vec2::new(620.0, FIELD + ROW * ROWS as f32 + KEYS);

/// What the person decided.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Decision {
    Copy(String, What),
    /// Look at the item in Scrigno: it has nothing to copy.
    Open(String),
    Leave,
}

pub(super) fn show(ui: &mut egui::Ui, search: &mut Search, items: &[Item]) -> Option<Decision> {
    let all = ui.max_rect();
    paint::backdrop(ui.painter(), all);
    if let Some(over) = &search.over {
        if let Some(it) = &over.say {
            said(ui, it);
        }
        return None;
    }
    // before the field sees them: it would keep the arrows and give up the keyboard at Enter
    let (up, down) = ui.input_mut(|i| {
        let mut pressed = |key| i.count_and_consume_key(Modifiers::NONE, key);
        (pressed(Key::ArrowUp), pressed(Key::ArrowDown))
    });
    let what = enter(ui);
    let leave = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    field(ui, search);
    let found = find::found(items, &search.query, search.recent.as_deref());
    let last = found.len().saturating_sub(1);
    search.chosen = (search.chosen.min(last) + down).min(last).saturating_sub(up);
    let clicked = rows(ui, &found, search.chosen, &search.query);
    if let Some(row) = clicked {
        search.chosen = row;
    }
    let chosen = found.get(search.chosen);
    keys(ui, chosen.copied());
    if leave {
        return Some(Decision::Leave);
    }
    let what = what.or(clicked.map(|_| What::Main))?;
    let item = chosen?;
    if find::name(item, what).is_some() {
        Some(Decision::Copy(item.id.clone(), what))
    } else if what == What::Main {
        Some(Decision::Open(item.id.clone()))
    } else {
        None
    }
}

/// What Enter was pressed for. The plain one last: it would answer for the others too.
fn enter(ui: &egui::Ui) -> Option<What> {
    ui.input_mut(|i| {
        [
            (Modifiers::COMMAND, What::Second),
            (Modifiers::ALT, What::Third),
            (Modifiers::NONE, What::Main),
        ]
        .into_iter()
        .find(|(held, _)| i.consume_key(*held, Key::Enter))
        .map(|(_, what)| what)
    })
}

fn field(ui: &mut egui::Ui, search: &mut Search) {
    let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(ui.max_rect().width(), FIELD));
    Icon::Search.paint(
        ui.painter(),
        rect.left_center() + Vec2::new(SIDE + 18.0, 0.0),
        20.0,
        muted(),
    );
    let hint = t!("Search Scrigno", "Cerca in Scrigno");
    let text = rect.with_min_x(rect.left() + SIDE + 40.0).shrink2(Vec2::new(8.0, 0.0));
    let before = search.query.len();
    let edit = TextEdit::singleline(&mut search.query)
        .frame(egui::Frame::NONE)
        .font(FontId::new(20.0, medium()))
        .hint_text(RichText::new(hint).size(20.0).color(muted()))
        .margin(Margin::ZERO)
        .align(Align2::LEFT_CENTER)
        .min_size(Vec2::new(0.0, FIELD))
        .desired_width(text.width());
    let field = ui.put(text, edit).accessible_name(hint);
    field.request_focus();
    if field.changed() || before != search.query.len() {
        search.chosen = 0;
    }
}

/// The items in sight; the one that was clicked, by its place among all.
fn rows(ui: &mut egui::Ui, found: &[&Item], chosen: usize, query: &str) -> Option<usize> {
    let top = ui.max_rect().min + Vec2::new(SIDE, FIELD);
    let size = Vec2::new(ui.max_rect().width() - SIDE * 2.0, ROW);
    if found.is_empty() {
        let text = if query.trim().is_empty() {
            t!("There is nothing here yet", "Non c'è ancora niente")
        } else {
            t!("Nothing found", "Nessun risultato")
        };
        let middle = top + Vec2::new(size.x / 2.0, ROW * ROWS as f32 / 2.0);
        ui.painter().text(
            middle,
            Align2::CENTER_CENTER,
            text,
            FontId::new(15.0, medium()),
            muted(),
        );
        return None;
    }
    let first = (chosen + 1).saturating_sub(ROWS);
    let mut clicked = None;
    for (row, item) in found.iter().enumerate().skip(first).take(ROWS) {
        let place =
            Rect::from_min_size(top + Vec2::new(0.0, (row - first) as f32 * ROW), size).shrink2(Vec2::new(0.0, 3.0));
        let subtitle = item.subtitle();
        let response = ui.interact(place, ui.scope_id().with(("quick", &item.id)), Sense::click());
        response.widget_info(|| {
            let name = format!("{}, {subtitle}", item.title);
            egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, row == chosen, name)
        });
        if response.clicked() {
            clicked = Some(row);
        }
        let state = match (row == chosen, response.hovered()) {
            (true, _) => RowState::Selected,
            (_, true) => RowState::Hovered,
            _ => RowState::Rest,
        };
        draw(ui, place, item, &subtitle, state);
    }
    clicked
}

fn draw(ui: &egui::Ui, place: Rect, item: &Item, subtitle: &str, state: RowState) {
    let p = ui.painter();
    paint_row_card(p, place, state);
    let icon = Rect::from_center_size(place.left_center() + Vec2::new(28.0, 0.0), Vec2::splat(32.0));
    paint_icon(p, icon, item.category, &item.title);
    let (left, right) = (icon.right() + 12.0, place.right() - 16.0);
    let room = right - left;
    let title = FontId::new(15.0, semibold());
    let at = egui::pos2(left, place.center().y);
    let taken = paint::text_clipped(p, at, Align2::LEFT_CENTER, &item.title, title, ink(), room * 0.6);
    let font = FontId::new(13.5, medium());
    let at = egui::pos2(right, place.center().y);
    paint::text_clipped(
        p,
        at,
        Align2::RIGHT_CENTER,
        subtitle,
        font,
        muted(),
        room - taken - 16.0,
    );
}

/// The keys, and what each copies from the chosen item.
fn keys(ui: &egui::Ui, item: Option<&Item>) {
    let Some(item) = item else { return };
    let all = ui.max_rect();
    let mut at = egui::pos2(all.left() + SIDE + 4.0, all.bottom() - KEYS / 2.0);
    let main = find::name(item, What::Main).or(Some(t!("open in Scrigno", "apri in Scrigno")));
    for (key, name) in [
        ("↵", main),
        ("⌘↵", find::name(item, What::Second)),
        ("⌥↵", find::name(item, What::Third)),
    ] {
        let Some(name) = name else { continue };
        let key = ui
            .painter()
            .layout_no_wrap(shortcut(key), FontId::new(12.0, semibold()), ink());
        let cap = Rect::from_min_size(at - Vec2::new(0.0, 12.0), Vec2::new(key.size().x + 14.0, 24.0));
        ui.painter().rect_filled(cap, 7.0, pal().well);
        ui.painter().galley(cap.center() - key.size() / 2.0, key, ink());
        at.x = cap.right() + 8.0;
        let name = ui
            .painter()
            .layout_no_wrap(name.to_string(), FontId::new(13.0, medium()), muted());
        let width = name.size().x;
        ui.painter()
            .galley(at - Vec2::new(0.0, name.size().y / 2.0), name, muted());
        at.x += width + 22.0;
    }
}

/// What was copied, for the moment before the window goes.
fn said(ui: &mut egui::Ui, said: &Said) {
    let middle = ui.max_rect().center();
    let (icon, color) = if said.copied {
        (Icon::CircleCheck, pal().ok)
    } else {
        (Icon::CircleAlert, pal().danger)
    };
    icon.paint(ui.painter(), middle - Vec2::new(0.0, 26.0), 40.0, color);
    let line = Rect::from_center_size(middle + Vec2::new(0.0, 20.0), Vec2::new(SIZE.x - 60.0, 24.0));
    let label = egui::Label::new(RichText::new(&said.text).size(15.0).family(semibold()).color(ink())).truncate();
    ui.put(line, label);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Category;

    fn vault() -> Vec<Item> {
        let mut login = Item::new(Category::Login, "v");
        login.title = "GitHub".into();
        login.username = "anna".into();
        login.password = "pw".into();
        let mut note = Item::new(Category::SecureNote, "v");
        note.title = "Garden".into();
        vec![login, note]
    }

    /// The passes a window makes while these keys are pressed, one each, and the first decision.
    fn press(search: &mut Search, items: &[Item], keys: &[(Modifiers, Key)]) -> Option<Decision> {
        let ctx = egui::Context::default();
        crate::ui::theme::setup_style(&ctx);
        for (modifiers, key) in keys {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Default::default(), SIZE)),
                events: vec![egui::Event::Key {
                    key: *key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: *modifiers,
                }],
                ..Default::default()
            };
            let mut decision = None;
            let mut output = ctx.run_ui(input, |ui| decision = decision.take().or(show(ui, search, items)));
            output.textures_delta.clear();
            if decision.is_some() {
                return decision;
            }
        }
        None
    }

    fn typed(query: &str) -> Search {
        let mut search = Search::new(None);
        search.query = query.into();
        search
    }

    #[test]
    fn enter_copies_and_what_is_held_with_it_says_what() {
        let items = vault();
        let id = items[0].id.clone();
        let with = |held| press(&mut typed("git"), &items, &[(held, Key::Enter)]);
        assert_eq!(with(Modifiers::NONE), Some(Decision::Copy(id.clone(), What::Main)));
        assert_eq!(with(Modifiers::COMMAND), Some(Decision::Copy(id, What::Second)));
        assert_eq!(with(Modifiers::ALT), None, "no code: nothing is copied in its place");
    }

    #[test]
    fn the_arrows_choose_and_stop_at_the_ends() {
        let items = vault();
        let mut search = typed("g");
        let (up, down) = ((Modifiers::NONE, Key::ArrowUp), (Modifiers::NONE, Key::ArrowDown));
        assert_eq!(press(&mut search, &items, &[down, down, down]), None);
        assert_eq!(search.chosen, 1);
        let second = press(&mut search, &items, &[(Modifiers::NONE, Key::Enter)]);
        assert_eq!(
            second,
            Some(Decision::Copy(items[0].id.clone(), What::Main)),
            "after Garden"
        );
        press(&mut search, &items, &[up, up]);
        assert_eq!(search.chosen, 0);
    }

    #[test]
    fn an_item_with_nothing_to_copy_opens() {
        let items = vault();
        let open = press(&mut typed("garden"), &items, &[(Modifiers::NONE, Key::Enter)]);
        assert_eq!(open, Some(Decision::Open(items[1].id.clone())));
        assert_eq!(press(&mut typed("zzz"), &items, &[(Modifiers::NONE, Key::Enter)]), None);
    }

    #[test]
    fn escape_leaves_and_after_a_copy_no_key_does_anything() {
        let items = vault();
        let mut search = typed("git");
        let escape = [(Modifiers::NONE, Key::Escape)];
        assert_eq!(press(&mut search, &items, &escape), Some(Decision::Leave));
        search.finish(Some(Said {
            copied: true,
            text: "Copied".into(),
        }));
        assert_eq!(press(&mut search, &items, &[(Modifiers::NONE, Key::Enter)]), None);
    }
}
