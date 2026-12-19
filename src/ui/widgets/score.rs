//! The security score: a raised chip with the number, ringed by an arc as long as the score.

use super::Tone;
use crate::ui::paint::{self, BRAND, Stop};
use crate::ui::theme::{RING_DANGER, RING_WARN, bold, ink, pal};
use eframe::egui::{self, Align2, FontId, Pos2};

/// How the state of a score is told: a healthy vault in the brand colours, a middling one in amber, a poor one in
/// red. The words next to the ring say the same, so the colour is never the only signal.
pub(in crate::ui) fn score_tone(score: u32) -> Tone {
    match score {
        70.. => Tone::Ok,
        40..=69 => Tone::Warn,
        _ => Tone::Danger,
    }
}

fn stops(score: u32) -> Vec<Stop> {
    match score_tone(score) {
        Tone::Ok => BRAND.to_vec(),
        Tone::Warn => vec![Stop(0.0, RING_WARN[0]), Stop(1.0, RING_WARN[1])],
        _ => vec![Stop(0.0, RING_DANGER[0]), Stop(1.0, RING_DANGER[1])],
    }
}

/// Draws the score as a raised chip (diameter `size`) with the number in it and the ring around its rim: an arc
/// from the top, as long as the score, over a faint track.
pub(in crate::ui) fn paint_score_ring(p: &egui::Painter, center: Pos2, size: f32, score: u32) {
    let width = (size * 0.075).max(5.0);
    super::paint_chip(p, center, size / 2.0);
    paint::ring(
        p,
        center,
        size / 2.0 - width / 2.0 - 5.0,
        width,
        score.min(100) as f32 / 100.0,
        pal().line,
        &stops(score),
    );
    p.text(
        center,
        Align2::CENTER_CENTER,
        score.to_string(),
        FontId::new(size * 0.3, bold()),
        ink(),
    );
}
