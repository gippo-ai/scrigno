//! Strength meter: from entropy bits for generated passwords, from zxcvbn's guess estimate for typed ones,
//! both on one percent scale with the same named bands.

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Strength {
    None,
    Terrible,
    Weak,
    Fair,
    Good,
    VeryGood,
    Excellent,
    Fantastic,
}

impl Strength {
    pub fn label(self) -> &'static str {
        match self {
            Strength::None => "",
            Strength::Terrible => t!("Terrible", "Pessima"),
            Strength::Weak => t!("Weak", "Debole"),
            Strength::Fair => t!("Fair", "Discreta"),
            Strength::Good => t!("Good", "Buona"),
            Strength::VeryGood => t!("Very good", "Molto buona"),
            Strength::Excellent => t!("Excellent", "Eccellente"),
            Strength::Fantastic => t!("Fantastic", "Fantastica"),
        }
    }
}

/// For generated passwords, from entropy bits:
/// percent = min(100, bits / 75 * 100); categories split at 20/33/40/45/55/64 bits.
pub fn strength_from_bits(bits: f32) -> (Strength, u32) {
    let pct = ((bits / 75.0) * 100.0).max(0.0) as u32;
    let pct = pct.min(100);
    let cat = if bits < 1.192_092_9e-7 {
        Strength::None
    } else if bits <= 20.0 {
        Strength::Terrible
    } else if bits <= 33.0 {
        Strength::Weak
    } else if bits <= 40.0 {
        Strength::Fair
    } else if bits <= 45.0 {
        Strength::Good
    } else if bits <= 55.0 {
        Strength::VeryGood
    } else if bits <= 64.0 {
        Strength::Excellent
    } else {
        Strength::Fantastic
    };
    (cat, pct)
}

/// From a percent score: 0 none, <27 Terrible, <45 Weak,
/// <54 Fair, <61 Good, <74 Very good, <86 Excellent, otherwise Fantastic.
pub fn strength_from_percent(pct: u32) -> Strength {
    match pct {
        0 => Strength::None,
        1..=26 => Strength::Terrible,
        27..=44 => Strength::Weak,
        45..=53 => Strength::Fair,
        54..=60 => Strength::Good,
        61..=73 => Strength::VeryGood,
        74..=85 => Strength::Excellent,
        _ => Strength::Fantastic,
    }
}

/// Curve from zxcvbn's log10(guesses) to a percent score, linear between the points.
pub const ZXCVBN_CURVE: [(f32, f32); 7] = [
    (0.0, 1.0),
    (4.0, 8.0),
    (8.5, 45.0),
    (13.0, 57.0),
    (16.5, 73.0),
    (19.2, 85.0),
    (19.2658, 100.0),
];

pub fn percent_from_guesses_log10(x: f32) -> u32 {
    if x < 0.0 {
        return 0;
    }
    for w in ZXCVBN_CURVE.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x < x1 {
            let slope = (y1 - y0) / (x1 - x0);
            return (y0 + slope * (x - x0)).clamp(0.0, 100.0) as u32;
        }
    }
    100
}

/// Strength of a password someone typed: zxcvbn, then the curve and percent bands.
pub fn strength_of(pw: &str) -> (Strength, u32) {
    if pw.is_empty() {
        return (Strength::None, 0);
    }
    let e = zxcvbn::zxcvbn(pw, &[]);
    let pct = percent_from_guesses_log10(e.guesses_log10() as f32);
    (strength_from_percent(pct.max(1)), pct)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thresholds() {
        assert_eq!(strength_from_bits(20.0).0, Strength::Terrible);
        assert_eq!(strength_from_bits(20.1).0, Strength::Weak);
        assert_eq!(strength_from_bits(64.5).0, Strength::Fantastic);
        assert_eq!(percent_from_guesses_log10(4.0), 8);
        assert_eq!(percent_from_guesses_log10(30.0), 100);
        assert!(strength_of("password").0 <= Strength::Weak);
        assert!(strength_of("Tq7!vR2#pLx9@mWz4sK").0 >= Strength::VeryGood);
    }
}
