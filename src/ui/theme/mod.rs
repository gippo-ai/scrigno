//! Look of the whole app: two palettes (light and dark) derived from the brand kit in `brand/`, the fonts, and the
//! global egui style.
//!
//! - `mod`: the palettes, which one is active, and the colours that do not change with the theme
//! - `fonts`: Inter, the brand typeface, in four weights
//! - `style`: egui `Visuals` and spacing for both themes
//!
//! The palette is read through small functions (`ink()`, `accent()`, ...) so that call sites stay short. Which
//! palette answers is decided once per frame by [`sync`], from the theme egui resolved (system, light or dark).

mod fonts;
mod style;

use crate::vault::Category;
use eframe::egui::{self, Color32};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) use fonts::{bold, medium, semibold};
pub(super) use style::{fit_text_to_screen, setup_style};

const fn c3(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
const fn c4(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

/// Every colour the interface is drawn with, for one theme.
pub(super) struct Palette {
    pub dark: bool,
    /// Top-left and bottom-right of the window backdrop gradient.
    pub bg_top: Color32,
    pub bg_bottom: Color32,
    /// The always-dark navigation column.
    pub sidebar: Color32,
    /// Opaque surface of panels, pages and windows.
    pub panel: Color32,
    /// Translucent card laid over the backdrop, and its edge.
    pub glass: Color32,
    pub glass_edge: Color32,
    /// A quiet surface inside a panel (field rows, chips, secondary buttons).
    pub raised: Color32,
    pub raised_hover: Color32,
    pub code: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    /// Edge of a control that must be seen on its own (a checkbox): 3:1 against the surfaces it sits on.
    pub control_edge: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    /// The accent as text or an icon on `panel` (lighter in the dark theme to keep its contrast).
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
    pub warn: Color32,
    pub warn_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub shadow: Color32,
}

static LIGHT: Palette = Palette {
    dark: false,
    bg_top: c3(0xf8, 0xfa, 0xfd),
    bg_bottom: c3(0xf0, 0xf4, 0xfa),
    sidebar: c3(0x0d, 0x19, 0x31),
    panel: c3(0xff, 0xff, 0xff),
    glass: c4(0xff, 0xff, 0xff, 0xb8),
    glass_edge: c4(0x0b, 0x1f, 0x5b, 0x14),
    raised: c3(0xf4, 0xf7, 0xfb),
    raised_hover: c3(0xe9, 0xef, 0xf8),
    code: c3(0xee, 0xf2, 0xf8),
    line: c3(0xe3, 0xe9, 0xf1),
    line_strong: c3(0xcf, 0xd9, 0xe7),
    control_edge: c3(0x6f, 0x7f, 0xa3),
    text: c3(0x13, 0x23, 0x41),
    muted: c3(0x52, 0x65, 0x81),
    accent: c3(0x22, 0x5a, 0xdd),
    accent_text: c3(0x1b, 0x52, 0xcd),
    accent_soft: c4(0x00, 0x66, 0xff, 0x17),
    ok: c3(0x06, 0x78, 0x52),
    ok_soft: c3(0xe1, 0xf5, 0xec),
    warn: c3(0x9a, 0x52, 0x04),
    warn_soft: c3(0xfe, 0xf0, 0xd8),
    danger: c3(0xc2, 0x25, 0x35),
    danger_soft: c3(0xfd, 0xe9, 0xeb),
    shadow: c4(0x12, 0x26, 0x47, 0x10),
};

static DARK: Palette = Palette {
    dark: true,
    bg_top: c3(0x11, 0x19, 0x26),
    bg_bottom: c3(0x0d, 0x14, 0x21),
    sidebar: c3(0x08, 0x0f, 0x1c),
    panel: c3(0x18, 0x23, 0x34),
    glass: c4(0xff, 0xff, 0xff, 0x0f),
    glass_edge: c4(0xff, 0xff, 0xff, 0x1c),
    raised: c3(0x20, 0x2f, 0x44),
    raised_hover: c3(0x29, 0x3b, 0x55),
    code: c3(0x12, 0x1b, 0x2c),
    line: c3(0x2c, 0x3b, 0x50),
    line_strong: c3(0x40, 0x54, 0x72),
    control_edge: c3(0x74, 0x88, 0xbc),
    text: c3(0xed, 0xf3, 0xfc),
    muted: c3(0xa9, 0xbb, 0xd4),
    accent: c3(0x28, 0x61, 0xdc),
    accent_text: c3(0x8b, 0xb8, 0xff),
    accent_soft: c4(0x4d, 0x94, 0xff, 0x2a),
    ok: c3(0x34, 0xd3, 0x99),
    ok_soft: c4(0x34, 0xd3, 0x99, 0x24),
    warn: c3(0xfb, 0xbf, 0x24),
    warn_soft: c4(0xfb, 0xbf, 0x24, 0x1a),
    danger: c3(0xff, 0x6b, 0x77),
    danger_soft: c4(0xff, 0x6b, 0x77, 0x26),
    shadow: c4(0x00, 0x00, 0x08, 0x40),
};

/// A colour stored as three bytes (the colour of a vault, chosen by the person).
pub(super) fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

static DARK_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Picks the palette for this frame from the theme egui resolved. Called first in every frame.
pub(super) fn sync(ctx: &egui::Context) {
    DARK_ACTIVE.store(ctx.theme() == egui::Theme::Dark, Ordering::Relaxed);
}

pub(super) fn pal() -> &'static Palette {
    if DARK_ACTIVE.load(Ordering::Relaxed) {
        &DARK
    } else {
        &LIGHT
    }
}

pub(super) fn is_dark() -> bool {
    pal().dark
}

// --- brand colours, the same in both themes ---------------------------------------------------------------------
pub(super) const CYAN: Color32 = c3(0x00, 0xe5, 0xff);
pub(super) const ELECTRIC: Color32 = c3(0x00, 0x66, 0xff);
pub(super) const VIOLET: Color32 = c3(0x7a, 0x3d, 0xff);
pub(super) const NAVY: Color32 = c3(0x0b, 0x1f, 0x5b);
/// The blue-tinted shadow under a hero tile (the deep brand tiles on Home and Security).
pub(super) const HERO_SHADOW: Color32 = c4(0x0a, 0x32, 0xa2, 0x1d);
/// "Something needs a look" on the navy column and as the dot on the top bar's shield: one amber everywhere.
pub(super) const ATTENTION: Color32 = c3(0xfb, 0xbf, 0x24);
/// Fill of a destructive button: a red dark enough to carry white text in both themes.
pub(super) const DANGER_FILL: Color32 = c3(0xc2, 0x25, 0x35);
/// The score ring when the score is middling (amber) or poor (red): warm gradients that read on light and deep tiles.
pub(super) const RING_WARN: [Color32; 2] = [c3(0xfb, 0xbf, 0x24), c3(0xf5, 0x8a, 0x1f)];
pub(super) const RING_DANGER: [Color32; 2] = [c3(0xff, 0x8a, 0x6b), c3(0xe5, 0x39, 0x4a)];
/// Fill of the selected row of a list: the brand blue, a step deeper so white text on it reads at 4.5:1.
pub(super) const SELECTED: Color32 = c3(0x1e, 0x4f, 0xc3);
/// Text and icons on the navigation column.
pub(super) const SIDE_TEXT: Color32 = c3(0xe6, 0xec, 0xfa);
pub(super) const SIDE_MUTED: Color32 = c3(0x93, 0xa3, 0xca);

// --- short names for the active palette -------------------------------------------------------------------------
pub(super) fn ink() -> Color32 {
    pal().text
}
pub(super) fn muted() -> Color32 {
    pal().muted
}
pub(super) fn accent() -> Color32 {
    pal().accent
}
pub(super) fn accent_text() -> Color32 {
    pal().accent_text
}
pub(super) fn danger() -> Color32 {
    pal().danger
}
pub(super) fn warn() -> Color32 {
    pal().warn
}
pub(super) fn good() -> Color32 {
    pal().ok
}
pub(super) fn line() -> Color32 {
    pal().line
}
pub(super) fn raised() -> Color32 {
    pal().raised
}
pub(super) fn code_bg() -> Color32 {
    pal().code
}

/// Colour of a category's icon tile. Chosen to sit with the brand palette and to stay apart from each other.
pub(super) fn category_color(c: Category) -> Color32 {
    match c {
        Category::Login => ELECTRIC,
        Category::Password => VIOLET,
        Category::SecureNote => c3(0xb3, 0x6b, 0x00),
        Category::CreditCard => c3(0x0c, 0x9a, 0x6b),
        Category::Identity => c3(0x00, 0x8f, 0xb3),
        Category::SshKey => c3(0x33, 0x41, 0x55),
        Category::ApiCredential => c3(0xd6, 0x33, 0x84),
    }
}

/// The tinted tile of a category: its colour at a faint strength, stronger on the dark theme.
pub(super) fn category_tint(c: Category, dark: bool) -> Color32 {
    category_color(c).gamma_multiply(if dark { 0.34 } else { 0.13 })
}

/// Colour of a password's strength: red through amber and green to teal. Dark enough on the light theme (and light
/// enough on the dark one) to be read as text, not only seen as a fill.
pub(super) fn strength_color(s: crate::generator::Strength) -> Color32 {
    use crate::generator::Strength::*;
    let (light, dark) = match s {
        None => (c3(0x6b, 0x77, 0x93), c3(0x9a, 0xa7, 0xc7)),
        Terrible => (c3(0xc2, 0x25, 0x35), c3(0xff, 0x6b, 0x77)),
        Weak => (c3(0xb8, 0x50, 0x08), c3(0xff, 0x9d, 0x4d)),
        Fair => (c3(0x94, 0x65, 0x00), c3(0xfb, 0xbf, 0x24)),
        Good => (c3(0x58, 0x78, 0x00), c3(0xb5, 0xdb, 0x4a)),
        VeryGood => (c3(0x2a, 0x82, 0x1a), c3(0x6f, 0xdb, 0x5c)),
        Excellent => (c3(0x06, 0x78, 0x52), c3(0x34, 0xd3, 0x99)),
        Fantastic => (c3(0x0a, 0x76, 0x80), c3(0x2d, 0xd4, 0xe0)),
    };
    if is_dark() { dark } else { light }
}

/// A stable colour for a login's letter avatar, taken from the title so the same site always looks the same.
pub(super) fn avatar_color(title: &str) -> Color32 {
    const SET: [Color32; 6] = [
        c3(0x26, 0x55, 0xb8),
        c3(0x67, 0x42, 0xba),
        c3(0x06, 0x6a, 0x86),
        c3(0x00, 0x72, 0x58),
        c3(0xab, 0x4c, 0x07),
        c3(0xb2, 0x2d, 0x68),
    ];
    let h = title
        .to_lowercase()
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    SET[(h as usize) % SET.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance contrast between two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        fn lin(c: u8) -> f32 {
            let c = f32::from(c) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        let l = |c: Color32| 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b());
        let (hi, lo) = (l(a).max(l(b)), l(a).min(l(b)));
        (hi + 0.05) / (lo + 0.05)
    }

    /// Colour `fg` (possibly translucent) painted over `bg`.
    fn over(fg: Color32, bg: Color32) -> Color32 {
        bg.blend(fg)
    }

    #[test]
    fn text_colours_keep_their_contrast_in_both_themes() {
        for p in [&LIGHT, &DARK] {
            let name = if p.dark { "dark" } else { "light" };
            for (label, fg, bg, min) in [
                ("text on panel", p.text, p.panel, 7.0),
                ("muted on panel", p.muted, p.panel, 4.5),
                ("muted on raised", p.muted, p.raised, 4.5),
                ("muted on backdrop", p.muted, p.bg_bottom, 4.5),
                ("accent text on panel", p.accent_text, p.panel, 4.5),
                ("accent text on raised", p.accent_text, p.raised, 4.5),
                ("ok on its tint", p.ok, over(p.ok_soft, p.panel), 4.5),
                ("warn on its tint", p.warn, over(p.warn_soft, p.panel), 4.5),
                ("danger on its tint", p.danger, over(p.danger_soft, p.panel), 4.5),
                ("danger on panel", p.danger, p.panel, 4.5),
                ("white on accent button", Color32::WHITE, p.accent, 4.5),
                ("checkbox edge on panel", p.control_edge, p.panel, 3.0),
                ("checkbox edge on raised", p.control_edge, p.raised, 3.0),
            ] {
                let c = contrast(fg, bg);
                assert!(c >= min, "{name}: {label} is {c:.2}:1, needs {min}:1");
            }
        }
    }

    #[test]
    fn primary_buttons_and_keyboard_focus_retain_contrast() {
        for stop in crate::ui::paint::CTA {
            let hovered = over(Color32::from_white_alpha(12), stop.1);
            assert!(contrast(Color32::WHITE, hovered) >= 4.5);
        }
        for p in [&LIGHT, &DARK] {
            let ring = if p.dark { CYAN } else { p.accent };
            for surface in [p.panel, p.raised, p.bg_bottom] {
                assert!(contrast(ring, surface) >= 3.0);
            }
            assert!(contrast(CYAN, p.sidebar) >= 3.0);
        }
    }

    #[test]
    fn white_text_reads_on_the_selected_row() {
        assert!(contrast(Color32::WHITE, SELECTED) >= 4.5);
        // the second line of a row is white at 90 %
        assert!(contrast(over(Color32::from_white_alpha(230), SELECTED), SELECTED) >= 4.5);
    }

    #[test]
    fn sidebar_text_is_readable_on_the_navigation_column() {
        for p in [&LIGHT, &DARK] {
            assert!(contrast(SIDE_TEXT, p.sidebar) >= 7.0);
            assert!(contrast(SIDE_MUTED, p.sidebar) >= 4.5);
        }
    }

    #[test]
    fn an_avatar_colour_is_stable_and_carries_white_text() {
        assert_eq!(avatar_color("Netflix"), avatar_color("netflix"));
        for t in ["Google", "GitHub", "Microsoft", "Netflix", "Banca", "Posta", "x", ""] {
            assert!(contrast(Color32::WHITE, avatar_color(t)) >= 4.5, "{t}");
        }
    }
}
