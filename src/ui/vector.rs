//! Vector artwork (the icons and the brand marks) rasterised at the exact device-pixel size it is drawn at.
//!
//! A bitmap made once at one size and scaled by the GPU is soft at every other size, and at 1x (a 1080p monitor) a
//! 16 pt icon squeezed out of a 96 px image turns to mush. Here each SVG is drawn by `resvg` for the pixels it will
//! cover, and the rectangle is snapped to the pixel grid, so one texel lands on one pixel. Textures are cached per
//! source and pixel size: a window moved to a screen with another scale gets new ones on its first frame there.

use eframe::egui::{Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Above this many textures the cache starts over (a window dragged across screens of several scales, many times).
const CACHE_LIMIT: usize = 768;

/// Rasterises `svg` to `width` by `height` pixels, stretched to fill them, in premultiplied alpha.
pub(super) fn rasterise(svg: &str, width: u32, height: u32) -> Option<ColorImage> {
    // the artwork is self-contained: an `<image>` reference is never read from disk or decoded
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &resolvers).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(width.max(1), height.max(1))?;
    let size = tree.size();
    let scale = tiny_skia::Transform::from_scale(
        pixmap.width() as f32 / size.width(),
        pixmap.height() as f32 / size.height(),
    );
    resvg::render(&tree, scale, &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied(
        [pixmap.width() as usize, pixmap.height() as usize],
        pixmap.data(),
    ))
}

/// The rectangle of `size` points centred on `center`, moved and sized to whole device pixels, and its size in pixels.
pub(super) fn snap(center: Pos2, size: Vec2, ppp: f32) -> (Rect, [u32; 2]) {
    let w = (size.x * ppp).round().max(1.0);
    let h = (size.y * ppp).round().max(1.0);
    let min = Pos2::new(
        ((center.x * ppp) - w / 2.0).round() / ppp,
        ((center.y * ppp) - h / 2.0).round() / ppp,
    );
    (Rect::from_min_size(min, Vec2::new(w, h) / ppp), [w as u32, h as u32])
}

type Key = (&'static str, u32, [u32; 2]);

fn cache() -> &'static Mutex<HashMap<Key, TextureHandle>> {
    static CACHE: OnceLock<Mutex<HashMap<Key, TextureHandle>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Draws a vector image into `rect` (snapped to pixels around its centre), tinted by `tint` (white keeps the colours).
///
/// `name` and `variant` identify the artwork for the cache; `source` makes the SVG text on a cache miss.
pub(super) fn paint(
    p: &Painter,
    name: &'static str,
    variant: u32,
    rect: Rect,
    tint: Color32,
    source: impl FnOnce() -> Option<String>,
) {
    let ppp = p.ctx().pixels_per_point();
    let (snapped, px) = snap(rect.center(), rect.size(), ppp);
    let Ok(mut cache) = cache().lock() else { return };
    let key = (name, variant, px);
    let id = match cache.get(&key) {
        Some(t) => t.id(),
        None => {
            let Some(image) = source().and_then(|svg| rasterise(&svg, px[0], px[1])) else {
                return;
            };
            if cache.len() >= CACHE_LIMIT {
                cache.clear();
            }
            // one texel per pixel: no mipmaps, and linear filtering only matters while a rect is mid-animation
            let handle = p.ctx().load_texture(name, image, TextureOptions::LINEAR);
            let id = handle.id();
            cache.insert(key, handle);
            id
        }
    };
    p.image(id, snapped, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
}

/// How much ink an image holds (the sum of its alpha).
#[cfg(test)]
pub(super) fn alpha_sum(image: &ColorImage) -> u64 {
    image.pixels().iter().map(|p| u64::from(p.a())).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapped_rect_starts_and_ends_on_whole_pixels() {
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            let (rect, px) = snap(Pos2::new(100.37, 40.81), Vec2::splat(18.56), ppp);
            for v in [rect.min.x, rect.min.y, rect.max.x, rect.max.y] {
                let device = v * ppp;
                assert!((device - device.round()).abs() < 1e-3, "{v} at {ppp}");
            }
            assert_eq!(px[0], (18.56 * ppp).round() as u32);
        }
    }

    #[test]
    fn a_square_svg_fills_the_pixels_it_is_given() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#fff"/></svg>"##;
        let image = rasterise(svg, 7, 3).expect("renders");
        assert_eq!(image.resolution(), [7, 3]);
        assert_eq!(alpha_sum(&image), 7 * 3 * 255);
    }

    #[test]
    fn broken_svg_is_none_not_a_panic() {
        assert!(rasterise("<svg", 8, 8).is_none());
        assert!(rasterise("not svg at all", 8, 8).is_none());
    }
}
