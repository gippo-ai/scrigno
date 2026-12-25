//! Brand images from `brand/` (kit v2.4): the symbol, the horizontal lockup for a light and for a dark ground, and the
//! window icon.
//!
//! The marks are the kit's SVGs, rasterised for the exact pixels they cover (see `vector`), so they stay sharp on a 1x
//! monitor and on a Retina one alike. The window icon is the kit's PNG, which the OS scales itself.

use super::vector;
use eframe::egui::{self, Color32, Painter, Rect, Vec2};
use image::ImageFormat;

const SYMBOL: &str = include_str!("../../brand/logo/svg/scrigno-symbol-gradient.svg");
const LOCKUP_ON_DARK: &str = include_str!("../../brand/logo/svg/scrigno-horizontal-dark.svg");
const LOCKUP_ON_LIGHT: &str = include_str!("../../brand/logo/svg/scrigno-horizontal-light.svg");
const APP_ICON: &[u8] = include_bytes!("../../brand/app-icon/scrigno-app-dark-256.png");

/// A vector mark and the size (in points) it is usually drawn at.
#[derive(Clone, Copy)]
pub(super) struct Picture {
    name: &'static str,
    svg: &'static str,
    pub size: Vec2,
}

impl Picture {
    /// `width` points wide, as tall as the artwork's proportions make it.
    fn new(name: &'static str, svg: &'static str, width: f32) -> Self {
        let aspect = view_box(svg).map_or(1.0, |(w, h)| h / w);
        Picture {
            name,
            svg,
            size: Vec2::new(width, width * aspect),
        }
    }

    /// Draws the mark into `rect`, tinted by `tint` (white keeps its colours; a white alpha fades it).
    pub(super) fn paint(&self, p: &Painter, rect: Rect, tint: Color32) {
        let svg = self.svg;
        vector::paint(p, self.name, 0, rect, tint, || Some(svg.to_owned()));
    }

    /// Takes room for the mark at `size` in the layout and draws it there.
    pub(super) fn show(&self, ui: &mut egui::Ui, size: Vec2) {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        if ui.is_rect_visible(rect) {
            self.paint(ui.painter(), rect, Color32::WHITE);
        }
    }
}

/// Width and height of an SVG's `viewBox`.
fn view_box(svg: &str) -> Option<(f32, f32)> {
    let start = svg.find("viewBox=\"")? + "viewBox=\"".len();
    let len = svg[start..].find('"')?;
    let mut numbers = svg[start..start + len]
        .split_whitespace()
        .skip(2)
        .map(str::parse::<f32>);
    let (w, h) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    (w > 0.0 && h > 0.0).then_some((w, h))
}

#[derive(Clone, Copy)]
pub(super) struct Brand {
    /// The coloured symbol, large (hero) and small (headers, forms).
    pub symbol: Picture,
    pub symbol_small: Picture,
    /// Symbol plus wordmark, for the head of the sidebar: one for each theme's ground.
    lockup_on_light: Picture,
    lockup_on_dark: Picture,
}

impl Brand {
    pub(super) fn load() -> Self {
        Brand {
            symbol: Picture::new("brand-symbol", SYMBOL, 360.0),
            symbol_small: Picture::new("brand-symbol", SYMBOL, 64.0),
            lockup_on_light: Picture::new("brand-lockup-light", LOCKUP_ON_LIGHT, 150.0),
            lockup_on_dark: Picture::new("brand-lockup-dark", LOCKUP_ON_DARK, 150.0),
        }
    }

    /// The lockup that reads on the ground of the active theme.
    pub(super) fn lockup(&self) -> Picture {
        if super::theme::is_dark() {
            self.lockup_on_dark
        } else {
            self.lockup_on_light
        }
    }
}

/// The window icon (Windows and Linux show it; macOS takes the icon from the app bundle).
pub fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(APP_ICON, ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_brand_image_renders() {
        for (name, svg) in [
            ("symbol", SYMBOL),
            ("lockup on light", LOCKUP_ON_LIGHT),
            ("lockup on dark", LOCKUP_ON_DARK),
        ] {
            let (w, h) = view_box(svg).unwrap_or_else(|| panic!("{name} has no viewBox"));
            let px = [120, (120.0 * h / w).round() as u32];
            let img = vector::rasterise(svg, px[0], px[1]).unwrap_or_else(|| panic!("{name} does not render"));
            assert!(vector::alpha_sum(&img) > 0, "{name} is empty");
        }
        let icon = window_icon().expect("window icon");
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }

    #[test]
    fn the_lockup_keeps_the_kit_proportions() {
        let brand = Brand::load();
        for lockup in [brand.lockup_on_light, brand.lockup_on_dark] {
            assert_eq!(lockup.size.x, 150.0);
            assert!((lockup.size.y - 150.0 * 305.0 / 1340.0).abs() < 0.01);
        }
    }

    #[test]
    fn a_transparent_edge_stays_transparent() {
        let img = vector::rasterise(SYMBOL, 64, 64).expect("symbol");
        // the corner of the symbol's square canvas is empty
        let corner = img.pixels()[0];
        assert_eq!(corner.a(), 0, "{corner:?}");
    }
}
