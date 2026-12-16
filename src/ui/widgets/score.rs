//! The security score as a ring.

use super::Tone;
use crate::ui::paint::{self, BRAND, Stop};
use crate::ui::theme::{RING_DANGER, RING_WARN, bold};
use eframe::egui::{self, Align2, Color32, FontId, Pos2};

/// How the state of a score is told: a healthy vault in the brand colours, a middling one in amber, a poor one in
/// red. The words next to the ring say the same, so the colour is never the only signal.
pub(in crate::ui) fn score_tone(score: u32) -> Tone {
    match score {
        70.. => Tone::Ok,
        40..=69 => Tone::Warn,
        _ => Tone::Danger,
    }
}

fn stops(score: u32, on_dark: bool) -> Vec<Stop> {
    match score_tone(score) {
        Tone::Ok if on_dark => vec![Stop(0.0, Color32::WHITE), Stop(1.0, crate::ui::theme::CYAN)],
        Tone::Ok => BRAND.to_vec(),
        Tone::Warn => vec![Stop(0.0, RING_WARN[0]), Stop(1.0, RING_WARN[1])],
        _ => vec![Stop(0.0, RING_DANGER[0]), Stop(1.0, RING_DANGER[1])],
    }
}

/// Draws the ring (diameter `size`) with the score in its middle; `on_dark` for a ring on the deep gradient. `number`
/// is the colour of the digits; `track` the unfilled part of the ring.
pub(in crate::ui) fn paint_score_ring(
    p: &egui::Painter,
    center: Pos2,
    size: f32,
    score: u32,
    on_dark: bool,
    track: Color32,
    number: Color32,
) {
    let width = (size * 0.1).max(5.0);
    paint::ring(
        p,
        center,
        size / 2.0 - width / 2.0,
        width,
        score.min(100) as f32 / 100.0,
        track,
        &stops(score, on_dark),
    );
    p.text(
        center,
        Align2::CENTER_CENTER,
        score.to_string(),
        FontId::new(size * 0.34, bold()),
        number,
    );
}
