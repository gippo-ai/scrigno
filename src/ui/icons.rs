//! Icons: the Phosphor Duotone set (MIT, `assets/icons/`), rendered to PNGs by `scripts/build-icons.mjs` and embedded.
//!
//! Each icon comes in three looks. `Mask` is white and takes any colour at draw time (the ordinary icons: copy, eye,
//! close); `Brand` and `Glow` carry the brand gradient (electric to violet on light surfaces, cyan to blue to violet on
//! the navy column and the dark theme) and are used where an icon names a place or a kind of thing: the sidebar, the
//! item categories, the empty states. Textures are made the first time an icon is drawn.

use super::theme::is_dark;
use crate::vault::Category;
use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, TextureHandle, TextureId, TextureOptions, Vec2};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Look {
    Mask,
    Brand,
    Glow,
}

macro_rules! icons {
    ($($name:ident),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        pub(super) enum Icon { $($name),* }

        impl Icon {
            #[cfg(test)]
            const ALL: &'static [Icon] = &[$(Icon::$name),*];

            fn bytes(self, look: Look) -> &'static [u8] {
                match (self, look) {
                    $(
                        (Icon::$name, Look::Mask) => include_bytes!(concat!("../../assets/icons/", stringify!($name), ".mask.png")),
                        (Icon::$name, Look::Brand) => include_bytes!(concat!("../../assets/icons/", stringify!($name), ".brand.png")),
                        (Icon::$name, Look::Glow) => include_bytes!(concat!("../../assets/icons/", stringify!($name), ".glow.png")),
                    )*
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

fn cache() -> &'static Mutex<HashMap<(Icon, Look), TextureHandle>> {
    static CACHE: OnceLock<Mutex<HashMap<(Icon, Look), TextureHandle>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The texture of an icon in a look, made on first use.
fn texture(ctx: &egui::Context, icon: Icon, look: Look) -> Option<TextureId> {
    let mut cache = cache().lock().ok()?;
    if let Some(t) = cache.get(&(icon, look)) {
        return Some(t.id());
    }
    let img = image::load_from_memory_with_format(icon.bytes(look), image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let options = TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..TextureOptions::LINEAR
    };
    let handle = ctx.load_texture("icon", color, options);
    let id = handle.id();
    cache.insert((icon, look), handle);
    Some(id)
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
        let Some(id) = texture(p.ctx(), self, look) else { return };
        let rect = Rect::from_center_size(center, Vec2::splat(size * OVERSCAN));
        p.image(id, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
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
    fn every_icon_exists_in_every_look_and_is_a_square_png() {
        for icon in Icon::ALL {
            for look in [Look::Mask, Look::Brand, Look::Glow] {
                let img = image::load_from_memory_with_format(icon.bytes(look), image::ImageFormat::Png)
                    .expect("icon decodes")
                    .to_rgba8();
                assert_eq!(img.width(), img.height());
                assert!(img.pixels().any(|p| p.0[3] > 0), "an icon is not empty");
            }
        }
    }
}
