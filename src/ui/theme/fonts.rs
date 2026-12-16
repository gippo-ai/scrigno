//! Fonts: Inter, the brand typeface, in four weights.
//!
//! egui has no font weights, so each weight is its own family. `Proportional` (and so every plain label) is Inter
//! Regular; [`medium`], [`semibold`] and [`bold`] name the heavier ones. Every family
//! falls back to egui's built-in fonts for what Inter's Latin subset lacks (arrows, symbols, emoji).
//!
//! Files: `assets/fonts/` (Inter, under the SIL OFL 1.1; the licence is next to the files).

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-Bold.ttf");

pub(in crate::ui) fn medium() -> FontFamily {
    FontFamily::Name("inter-medium".into())
}
pub(in crate::ui) fn semibold() -> FontFamily {
    FontFamily::Name("inter-semibold".into())
}
pub(in crate::ui) fn bold() -> FontFamily {
    FontFamily::Name("inter-bold".into())
}

pub(super) fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        ("inter-regular", INTER_REGULAR),
        ("inter-medium", INTER_MEDIUM),
        ("inter-semibold", INTER_SEMIBOLD),
        ("inter-bold", INTER_BOLD),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    // what Inter lacks is taken from egui's own fonts, in their usual order
    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let with_fallbacks = |first: &str| {
        let mut v = vec![first.to_string()];
        v.extend(fallbacks.iter().cloned());
        v
    };
    fonts
        .families
        .insert(FontFamily::Proportional, with_fallbacks("inter-regular"));
    fonts.families.insert(medium(), with_fallbacks("inter-medium"));
    fonts.families.insert(semibold(), with_fallbacks("inter-semibold"));
    fonts.families.insert(bold(), with_fallbacks("inter-bold"));
    ctx.set_fonts(fonts);
}
