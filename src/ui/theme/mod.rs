//! Look of the whole app: two palettes (light and dark), the brand colours from the kit in `brand/`, the fonts, and
//! the global egui style. The ground is a quiet grey; cards are frosted white over it; violet is the one action.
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
    /// Top-left and bottom-right of the window ground: the quiet grey everything floats on.
    pub bg_top: Color32,
    pub bg_bottom: Color32,
    /// Opaque surface of windows, menus and pop-ups (what a frosted card looks like with nothing behind it).
    pub panel: Color32,
    /// The frosted card laid over the ground, and its bright rim.
    pub glass: Color32,
    pub glass_edge: Color32,
    /// The lifted surface inside a card: list rows, groups of fields, text fields, secondary buttons, round chips.
    pub raised: Color32,
    pub raised_hover: Color32,
    /// A recessed area inside a card (a "well"), and the concentric rings drawn in it.
    pub well: Color32,
    pub ring: Color32,
    pub code: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    /// Edge of a control that must be seen on its own (a checkbox): 3:1 against the surfaces it sits on.
    pub control_edge: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    /// The accent as text or an icon on a surface (lighter in the dark theme to keep its contrast).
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
    bg_top: c3(0xe9, 0xe7, 0xe6),
    bg_bottom: c3(0xd7, 0xd3, 0xd2),
    panel: c3(0xf4, 0xf3, 0xf2),
    glass: c4(0xff, 0xff, 0xff, 0xb3),
    glass_edge: c4(0xff, 0xff, 0xff, 0xf0),
    raised: c3(0xff, 0xff, 0xff),
    raised_hover: c3(0xf6, 0xf3, 0xff),
    well: c4(0x2a, 0x26, 0x28, 0x12),
    ring: c4(0xff, 0xff, 0xff, 0xb4),
    code: c3(0xee, 0xec, 0xeb),
    line: c3(0xe6, 0xe3, 0xe2),
    line_strong: c3(0xcf, 0xcb, 0xca),
    control_edge: c3(0x74, 0x72, 0x8a),
    text: c3(0x17, 0x1c, 0x36),
    muted: c3(0x4e, 0x54, 0x6e),
    accent: c3(0x6e, 0x3a, 0xf2),
    accent_text: c3(0x5a, 0x2d, 0xd9),
    accent_soft: c4(0x7a, 0x3d, 0xff, 0x1c),
    ok: c3(0x05, 0x66, 0x47),
    ok_soft: c3(0xe1, 0xf5, 0xec),
    warn: c3(0x84, 0x43, 0x03),
    warn_soft: c3(0xfe, 0xf0, 0xd8),
    danger: c3(0xad, 0x1b, 0x2b),
    danger_soft: c3(0xfd, 0xe9, 0xeb),
    shadow: c4(0x22, 0x1e, 0x46, 0x1f),
};

static DARK: Palette = Palette {
    dark: true,
    bg_top: c3(0x1c, 0x1b, 0x24),
    bg_bottom: c3(0x13, 0x12, 0x19),
    panel: c3(0x23, 0x22, 0x2d),
    glass: c3(0x22, 0x21, 0x2c),
    glass_edge: c4(0xff, 0xff, 0xff, 0x20),
    raised: c3(0x2d, 0x2c, 0x3a),
    raised_hover: c3(0x38, 0x36, 0x4a),
    well: c4(0x00, 0x00, 0x00, 0x42),
    ring: c4(0xff, 0xff, 0xff, 0x16),
    code: c3(0x18, 0x17, 0x20),
    line: c3(0x3a, 0x39, 0x48),
    line_strong: c3(0x4e, 0x4c, 0x62),
    control_edge: c3(0x8c, 0x8a, 0xac),
    text: c3(0xef, 0xee, 0xf6),
    muted: c3(0xae, 0xae, 0xc6),
    accent: c3(0x6e, 0x3a, 0xf2),
    accent_text: c3(0xbb, 0xa6, 0xff),
    accent_soft: c4(0x9b, 0x7b, 0xff, 0x30),
    ok: c3(0x34, 0xd3, 0x99),
    ok_soft: c4(0x34, 0xd3, 0x99, 0x24),
    warn: c3(0xfb, 0xbf, 0x24),
    warn_soft: c4(0xfb, 0xbf, 0x24, 0x1a),
    danger: c3(0xff, 0x6b, 0x77),
    danger_soft: c4(0xff, 0x6b, 0x77, 0x26),
    shadow: c4(0x00, 0x00, 0x00, 0x55),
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
/// Where the main action's fill starts: the brand's violet leaning to its electric blue. It ends in [`VIOLET`].
pub(super) const ACTION_FROM: Color32 = c3(0x5b, 0x46, 0xf6);
/// The violet-tinted shadow that lifts the main action off its surface.
pub(super) const ACTION_SHADOW: Color32 = c4(0x5a, 0x2d, 0xd9, 0x4d);
/// "Something needs a look": one amber wherever it appears (the sidebar's count, the dot on the top bar's shield).
pub(super) const ATTENTION: Color32 = c3(0xfb, 0xbf, 0x24);
/// The same amber, deep enough to tint a chip and to be its icon.
pub(super) const ATTENTION_INK: Color32 = c3(0xb3, 0x6b, 0x00);
/// Text on a fill of [`ATTENTION`] (the count in the sidebar's amber pill).
pub(super) const ON_ATTENTION: Color32 = c3(0x3a, 0x26, 0x00);
/// Fill of a destructive button: a red dark enough to carry white text in both themes.
pub(super) const DANGER_FILL: Color32 = c3(0xad, 0x1b, 0x2b);
/// The score ring when the score is middling (amber) or poor (red): warm gradients that read on light and dark wells.
pub(super) const RING_WARN: [Color32; 2] = [c3(0xfb, 0xbf, 0x24), c3(0xf5, 0x8a, 0x1f)];
pub(super) const RING_DANGER: [Color32; 2] = [c3(0xff, 0x8a, 0x6b), c3(0xe5, 0x39, 0x4a)];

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

/// A colour as the fill and the ink of a small tinted shape (a round chip, a letter tile): the colour at a faint
/// strength under an icon or a letter in the colour itself, lightened on the dark theme so it still reads.
pub(super) fn tinted(c: Color32) -> (Color32, Color32) {
    tinted_for(c, is_dark())
}

fn tinted_for(c: Color32, dark: bool) -> (Color32, Color32) {
    if dark {
        (c.gamma_multiply(0.30), c.lerp_to_gamma(Color32::WHITE, 0.62))
    } else {
        // deepened towards the ink: a pure hue on its own pale tint is too faint to read as a letter or an icon
        (c.gamma_multiply(0.15), c.lerp_to_gamma(LIGHT.text, 0.34))
    }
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

/// Colour of a password's strength: red through amber and green to teal. Dark enough on the light theme (and light
/// enough on the dark one) to be read as text, not only seen as a fill.
pub(super) fn strength_color(s: crate::generator::Strength) -> Color32 {
    use crate::generator::Strength::*;
    let (light, dark) = match s {
        None => (c3(0x6b, 0x77, 0x93), c3(0x9a, 0xa7, 0xc7)),
        Terrible => (c3(0xad, 0x1b, 0x2b), c3(0xff, 0x6b, 0x77)),
        Weak => (c3(0xb8, 0x50, 0x08), c3(0xff, 0x9d, 0x4d)),
        Fair => (c3(0x94, 0x65, 0x00), c3(0xfb, 0xbf, 0x24)),
        Good => (c3(0x58, 0x78, 0x00), c3(0xb5, 0xdb, 0x4a)),
        VeryGood => (c3(0x2a, 0x82, 0x1a), c3(0x6f, 0xdb, 0x5c)),
        Excellent => (c3(0x05, 0x66, 0x47), c3(0x34, 0xd3, 0x99)),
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
        }
    }

    #[test]
    fn text_on_the_ground_and_on_a_frosted_card_keeps_its_contrast() {
        // the sidebar and the page titles sit on the bare ground; cards are a translucent white over it
        for p in [&LIGHT, &DARK] {
            for ground in [p.bg_top, p.bg_bottom] {
                let card = over(p.glass, ground);
                for surface in [ground, card, over(p.well, card)] {
                    assert!(contrast(p.text, surface) >= 7.0);
                    assert!(contrast(p.muted, surface) >= 4.5);
                    assert!(contrast(p.accent_text, surface) >= 4.5);
                    assert!(contrast(p.danger, surface) >= 4.5);
                    assert!(contrast(p.ok, surface) >= 4.5);
                    assert!(contrast(p.warn, surface) >= 4.5);
                }
            }
        }
    }

    #[test]
    fn a_tinted_chip_or_letter_reads_on_its_own_tint_in_both_themes() {
        let colours = Category::ALL.iter().map(|c| category_color(*c));
        let avatars = ["Google", "GitHub", "Microsoft", "Netflix", "Banca", "Posta", "x", ""].map(avatar_color);
        for base in colours.chain(avatars).chain([ATTENTION_INK, VIOLET, ELECTRIC]) {
            for p in [&LIGHT, &DARK] {
                let (fill, fg) = tinted_for(base, p.dark);
                for surface in [p.raised, over(p.glass, p.bg_bottom), p.bg_bottom] {
                    let c = contrast(fg, over(fill, surface));
                    assert!(
                        c >= 3.0,
                        "{base:?} on its tint ({}) is {c:.2}:1",
                        if p.dark { "dark" } else { "light" }
                    );
                }
            }
        }
    }

    #[test]
    fn an_avatar_colour_is_stable() {
        assert_eq!(avatar_color("Netflix"), avatar_color("netflix"));
    }
}
