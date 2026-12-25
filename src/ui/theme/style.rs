//! egui `Visuals`, spacing and text styles for both themes, built from the palettes.

use super::{DARK, LIGHT, Palette, fonts, semibold};
use eframe::egui::style::{HandleShape, ScrollStyle, WidgetVisuals};
use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Shadow, Stroke, TextStyle, Theme, Vec2};
use eframe::epaint::FontColorTransferFunction;

/// Below this many pixels per point a screen is "1x" (a 1080p monitor, not a Retina one).
const LOW_DENSITY: f32 = 1.5;

/// How glyph coverage becomes alpha. On a 1x screen both themes darken the stems a little (as the OS text renderers
/// do), or a 14 px stem of one pixel or less fades to grey; on a dense screen each theme keeps egui's own choice.
fn text_transfer(theme: Theme, pixels_per_point: f32) -> FontColorTransferFunction {
    if pixels_per_point < LOW_DENSITY {
        FontColorTransferFunction::TwoCoverageMinusCoverageSq
    } else if theme == Theme::Dark {
        FontColorTransferFunction::DARK_MODE_DEFAULT
    } else {
        FontColorTransferFunction::LIGHT_MODE_DEFAULT
    }
}

/// Fits the text rendering to the density of the screen the window is on now; a window dragged between a Retina
/// display and a 1080p monitor changes it. Cheap when nothing changed (the font atlas is rebuilt only on a change).
pub(in crate::ui) fn fit_text_to_screen(ctx: &egui::Context) {
    let ppp = ctx.pixels_per_point();
    for theme in [Theme::Light, Theme::Dark] {
        let want = text_transfer(theme, ppp);
        if ctx.style_of(theme).visuals.text_options.color_transfer_function != want {
            ctx.style_mut_of(theme, |s| s.visuals.text_options.color_transfer_function = want);
        }
    }
}

/// Fields and combo boxes are this round; buttons are pills and cards are rounder still (see `widgets`).
const CONTROL_RADIUS: u8 = 12;
/// Height of a button or a field: comfortable for a pointer, and above the 24 px minimum target size.
const CONTROL_HEIGHT: f32 = 38.0;

pub(in crate::ui) fn setup_style(ctx: &egui::Context) {
    fonts::install(ctx);
    ctx.set_visuals_of(Theme::Light, visuals(&LIGHT));
    ctx.set_visuals_of(Theme::Dark, visuals(&DARK));
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = Vec2::new(8.0, 8.0);
            s.spacing.button_padding = Vec2::new(14.0, 7.0);
            s.spacing.interact_size = Vec2::new(40.0, CONTROL_HEIGHT);
            s.spacing.window_margin = Margin::same(22);
            s.spacing.menu_margin = Margin::same(8);
            s.spacing.combo_height = 320.0;
            s.spacing.icon_width = 18.0;
            s.spacing.icon_width_inner = 10.0;
            s.spacing.scroll = ScrollStyle::floating();
            s.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
            s.text_styles.insert(TextStyle::Button, FontId::new(14.0, semibold()));
            s.text_styles.insert(TextStyle::Heading, FontId::new(19.0, semibold()));
            s.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));
            s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        });
    }
}

fn widget(fill: Color32, stroke: Color32, fg: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, stroke),
        corner_radius: CornerRadius::same(CONTROL_RADIUS),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

fn visuals(p: &Palette) -> egui::Visuals {
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    // whole-pixel glyph positions: binning to quarter pixels evens out kerning but blurs every stem on a 1x screen
    v.text_options.subpixel_binning = false;
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.glass_edge);
    v.window_corner_radius = CornerRadius::same(24);
    v.window_shadow = Shadow {
        offset: [0, 22],
        blur: 60,
        spread: 0,
        color: p.shadow,
    };
    v.popup_shadow = Shadow {
        offset: [0, 10],
        blur: 30,
        spread: 0,
        color: p.shadow,
    };
    v.menu_corner_radius = CornerRadius::same(16);
    v.faint_bg_color = p.raised;
    // text fields: the lifted white surface, with a hairline
    v.extreme_bg_color = p.raised;
    v.code.bg_color = p.code;
    v.hyperlink_color = p.accent_text;
    // hints and placeholders keep 4.5:1
    v.weak_text_color = Some(p.muted);
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.5, p.accent);
    v.text_cursor.stroke = Stroke::new(2.0, p.accent_text);

    v.widgets.noninteractive = widget(p.panel, p.line, p.text);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(12);
    // controls at rest: a quiet surface with a hairline
    v.widgets.inactive = widget(p.raised, p.line_strong, p.text);
    // the rail of a slider and the box of a checkbox use the strong fill: a step darker than a button
    v.widgets.inactive.bg_fill = p.line_strong;
    v.handle_shape = HandleShape::Circle;
    v.slider_trailing_fill = true;
    v.widgets.hovered = widget(p.raised_hover, p.line_strong, p.text);
    v.widgets.active = widget(p.accent_soft, p.accent, p.text);
    v.widgets.open = widget(p.panel, p.line_strong, p.text);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_1x_screen_darkens_the_stems_in_both_themes_and_a_dense_one_keeps_the_defaults() {
        for theme in [Theme::Light, Theme::Dark] {
            assert_eq!(
                text_transfer(theme, 1.0),
                FontColorTransferFunction::TwoCoverageMinusCoverageSq
            );
            assert_eq!(
                text_transfer(theme, 1.25),
                FontColorTransferFunction::TwoCoverageMinusCoverageSq
            );
        }
        assert_eq!(
            text_transfer(Theme::Light, 2.0),
            FontColorTransferFunction::LIGHT_MODE_DEFAULT
        );
        assert_eq!(
            text_transfer(Theme::Dark, 2.0),
            FontColorTransferFunction::DARK_MODE_DEFAULT
        );
    }
}
