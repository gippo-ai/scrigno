//! Icons: the Phosphor Duotone set (MIT, SVG sources in `assets/icons/src/`), embedded and rasterised at the exact
//! pixel size they are drawn at (see `vector`).
//!
//! Each icon comes in three looks. `Mask` is white and takes any colour at draw time (the ordinary icons: copy, eye,
//! close); it leaves out the duotone's faint fill, so a small control icon is a clean line on any surface. `Brand` and
//! `Glow` keep the fill and carry the brand gradient (electric to violet on light surfaces, cyan to blue to violet on
//! the navy column and the dark theme); they are used where an icon names a place or a kind of thing: the sidebar, the
//! item categories, the empty states.

use super::theme::is_dark;
use super::vector;
use crate::vault::Category;
use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Look {
    Mask,
    Brand,
    Glow,
}

macro_rules! icons {
    ($($name:ident),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub(super) enum Icon { $($name),* }

        impl Icon {
            #[cfg(test)]
            const ALL: &'static [Icon] = &[$(Icon::$name),*];

            /// The Phosphor source, `fill="currentColor"` on a 256 unit square.
            fn svg(self) -> &'static str {
                match self {
                    $(Icon::$name => include_str!(concat!("../../assets/icons/src/", stringify!($name), ".svg")),)*
                }
            }

            fn name(self) -> &'static str {
                match self {
                    $(Icon::$name => stringify!($name),)*
                }
            }
        }
    };
}

icons! {
    Home,
    CloudOff,
    Timer,
    ArrowRight,
    Layers,
    Star,
    ShieldCheck,
    ShieldAlert,
    Shield,
    Tag,
    Terminal,
    Archive,
    Trash,
    Settings,
    Lock,
    Unlock,
    Search,
    Plus,
    Dices,
    Copy,
    Eye,
    EyeOff,
    Pencil,
    More,
    Check,
    ChevronRight,
    ChevronDown,
    Download,
    Refresh,
    Close,
    Clock,
    Sun,
    Moon,
    Monitor,
    Key,
    LockKeyhole,
    Note,
    Card,
    IdCard,
    Braces,
    CircleCheck,
    CircleAlert,
    Git,
    Rotate,
}

/// How much larger than the size asked for an icon is drawn: the artwork leaves a margin inside its square, and call
/// sites speak in the size of the visible shape.
const OVERSCAN: f32 = 1.16;

/// The brand gradients, in the icons' 256 unit space, corner to corner of the drawn shape.
const BRAND_STOPS: &[(f32, &str)] = &[(0.0, "#0066FF"), (1.0, "#7A3DFF")];
const GLOW_STOPS: &[(f32, &str)] = &[(0.0, "#00E5FF"), (0.55, "#3D8BFF"), (1.0, "#9D7BFF")];

/// `svg` without its duotone layer (the paths drawn at `opacity="0.2"`).
fn without_duotone(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(start) = rest.find("<path") {
        let Some(len) = rest[start..].find("/>") else { break };
        let element = &rest[start..start + len + 2];
        out.push_str(&rest[..start]);
        if !element.contains("opacity=\"0.2\"") {
            out.push_str(element);
        }
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    out
}

/// The SVG text of an icon in a look.
fn source(icon: Icon, look: Look) -> String {
    let svg = icon.svg();
    let stops = match look {
        Look::Mask => return without_duotone(svg).replace("currentColor", "#ffffff"),
        Look::Brand => BRAND_STOPS,
        Look::Glow => GLOW_STOPS,
    };
    let stops: String = stops
        .iter()
        .map(|(offset, colour)| format!(r#"<stop offset="{offset}" stop-color="{colour}"/>"#))
        .collect();
    let defs = format!(
        r#"<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="28" y1="28" x2="228" y2="228">{stops}</linearGradient></defs>"#
    );
    let svg = svg.replace("currentColor", "url(#g)");
    match svg.find('>') {
        Some(end) => format!("{}{defs}{}", &svg[..=end], &svg[end + 1..]),
        None => svg,
    }
}

impl Icon {
    /// The icon of an item category.
    pub(super) fn of(c: Category) -> Icon {
        match c {
            Category::Login => Icon::Key,
            Category::Password => Icon::LockKeyhole,
            Category::SecureNote => Icon::Note,
            Category::CreditCard => Icon::Card,
            Category::Identity => Icon::IdCard,
            Category::SshKey => Icon::Terminal,
            Category::ApiCredential => Icon::Braces,
        }
    }

    fn draw(self, p: &egui::Painter, center: Pos2, size: f32, look: Look, tint: Color32) {
        let rect = Rect::from_center_size(center, Vec2::splat(size * OVERSCAN));
        vector::paint(p, self.name(), look as u32, rect, tint, || Some(source(self, look)));
    }

    /// Draws the icon in one colour, centred on `center`. `size` is the size of the visible shape.
    pub(super) fn paint(self, p: &egui::Painter, center: Pos2, size: f32, color: Color32) {
        self.draw(p, center, size, Look::Mask, color);
    }

    /// Draws the icon with the brand gradient. `on_navy` for the navy column; the dark theme also gets the light
    /// gradient, since the electric-to-violet one would sink into it.
    pub(super) fn art(self, p: &egui::Painter, center: Pos2, size: f32, on_navy: bool) {
        let look = if on_navy || is_dark() { Look::Glow } else { Look::Brand };
        self.draw(p, center, size, look, Color32::WHITE);
    }

    /// A coloured icon as a widget: room for it is made in the layout, next to text.
    pub(super) fn show(self, ui: &mut egui::Ui, size: f32, color: Color32) -> Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 2.0), Sense::hover());
        if ui.is_rect_visible(rect) {
            self.paint(ui.painter(), rect.center(), size, color);
        }
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_renders_in_every_look() {
        for icon in Icon::ALL {
            for look in [Look::Mask, Look::Brand, Look::Glow] {
                let image = vector::rasterise(&source(*icon, look), 24, 24)
                    .unwrap_or_else(|| panic!("{icon:?} does not parse"));
                assert!(vector::alpha_sum(&image) > 0, "{icon:?} is empty");
            }
        }
    }

    #[test]
    fn the_mask_look_drops_only_the_duotone_layer() {
        let lock = Icon::Lock.svg();
        let mask = without_duotone(lock);
        assert!(lock.contains("opacity=\"0.2\""));
        assert!(!mask.contains("opacity"));
        assert_eq!(mask.matches("<path").count(), lock.matches("<path").count() - 1);
        // an icon with no duotone layer is unchanged
        assert_eq!(without_duotone(Icon::Check.svg()), Icon::Check.svg());
    }

    #[test]
    fn the_gradient_looks_paint_with_the_gradient() {
        for look in [Look::Brand, Look::Glow] {
            let svg = source(Icon::Key, look);
            assert!(svg.contains(r#"fill="url(#g)""#) && svg.contains("<linearGradient id=\"g\""));
            assert!(!svg.contains("currentColor"));
        }
    }
}
