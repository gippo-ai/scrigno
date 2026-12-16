//! Brand images from `brand/` (kit v2.4): the symbol, a white watermark of it, the horizontal lockup for the navy column, and the window icon.
//!
//! The PNGs are embedded and resized once at start to about twice the size they are shown at, in premultiplied alpha so
//! the soft edges of the transparent logos do not pick up a dark fringe.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions, Vec2};
use image::{ImageFormat, imageops};

const SYMBOL: &[u8] = include_bytes!("../../brand/logo/png/scrigno-symbol-gradient-1024.png");
const SYMBOL_WHITE: &[u8] = include_bytes!("../../brand/logo/png/scrigno-symbol-mono-white-1200.png");
const LOCKUP_ON_NAVY: &[u8] = include_bytes!("../../brand/logo/png/scrigno-horizontal-dark-1920.png");
const APP_ICON: &[u8] = include_bytes!("../../brand/app-icon/scrigno-app-dark-256.png");

/// A decoded image and the size (in points) it is meant to be drawn at.
#[derive(Clone)]
pub(super) struct Picture {
    tex: TextureHandle,
    pub size: Vec2,
}

impl Picture {
    pub(super) fn id(&self) -> egui::TextureId {
        self.tex.id()
    }
}

#[derive(Clone)]
pub(super) struct Brand {
    /// The coloured symbol, large (hero) and small (headers, forms).
    pub symbol: Picture,
    pub symbol_small: Picture,
    /// The symbol in one white ink, for a faint watermark on a coloured surface.
    pub watermark: Picture,
    /// Symbol plus wordmark, for the navigation column (navy).
    pub lockup_on_navy: Picture,
}

/// Decodes `png` and resizes it to `width_px` wide, keeping the aspect ratio.
fn decode(png: &[u8], width_px: u32) -> Option<ColorImage> {
    let img = image::load_from_memory_with_format(png, ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let height_px = (f64::from(img.height()) * f64::from(width_px) / f64::from(img.width()))
        .round()
        .max(1.0) as u32;
    // premultiply before resizing, so transparent pixels do not drag their (black) colour into the edge
    let mut pre = img;
    for p in pre.pixels_mut() {
        let a = u32::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c = ((u32::from(*c) * a + 127) / 255) as u8;
        }
    }
    let out = imageops::resize(&pre, width_px, height_px, imageops::FilterType::Lanczos3);
    Some(ColorImage::from_rgba_premultiplied(
        [width_px as usize, height_px as usize],
        out.as_raw(),
    ))
}

fn picture(ctx: &egui::Context, name: &str, png: &[u8], width_pt: f32) -> Picture {
    // twice the points: sharp on a 2x display, and still fine on a 1x one
    let px = (width_pt * 2.0).round() as u32;
    let image = decode(png, px).unwrap_or_else(|| ColorImage::filled([1, 1], egui::Color32::TRANSPARENT));
    let aspect = image.size[1] as f32 / image.size[0] as f32;
    Picture {
        tex: ctx.load_texture(name, image, TextureOptions::LINEAR),
        size: Vec2::new(width_pt, width_pt * aspect),
    }
}

impl Brand {
    pub(super) fn load(ctx: &egui::Context) -> Self {
        Brand {
            symbol: picture(ctx, "brand-symbol", SYMBOL, 360.0),
            symbol_small: picture(ctx, "brand-symbol-small", SYMBOL, 64.0),
            watermark: picture(ctx, "brand-watermark", SYMBOL_WHITE, 240.0),
            lockup_on_navy: picture(ctx, "brand-lockup-navy", LOCKUP_ON_NAVY, 156.0),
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
    fn every_embedded_brand_image_decodes() {
        for (name, png) in [
            ("symbol", SYMBOL),
            ("symbol white", SYMBOL_WHITE),
            ("lockup on navy", LOCKUP_ON_NAVY),
        ] {
            let img = decode(png, 120).unwrap_or_else(|| panic!("{name} does not decode"));
            assert_eq!(img.size[0], 120, "{name}");
            assert!(img.size[1] > 0, "{name}");
        }
        let icon = window_icon().expect("window icon");
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }

    #[test]
    fn a_transparent_edge_stays_transparent_after_resizing() {
        let img = decode(SYMBOL, 64).expect("symbol");
        // the corner of the symbol's square canvas is empty
        let corner = img.pixels[0];
        assert_eq!(corner.a(), 0, "{corner:?}");
    }
}
