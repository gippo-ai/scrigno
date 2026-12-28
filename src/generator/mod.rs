//! Password generator and strength meter. Every password is drawn from the operating system's random source, and
//! its strength is the entropy of how it was made (not of what it looks like).
//!
//! `settings` holds the options, `strength` the meter, `words_*` the word lists.

mod settings;
mod strength;
mod words_en;
mod words_it;

pub use settings::{GenType, GeneratorSettings, Separator, WordLanguage};
pub use strength::{Strength, strength_from_bits, strength_of};

use crate::crypto::random;
use words_en::WORDS;
use words_it::{WORDS_IT, syllables};

/// Character sets. The symbols are a short set that sign-up forms almost always accept.
pub const DIGITS: &str = "0123456789";
pub const SYMBOLS: &str = "!@.-_*";
/// Look-alike characters left out of random passwords, so one read aloud or copied by hand stays right.
pub const LOOK_ALIKE: &str = "0O1Il5S";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";

fn without_look_alike(s: &str) -> Vec<char> {
    s.chars().filter(|c| !LOOK_ALIKE.contains(*c)).collect()
}

fn pick<T: Copy>(pool: &[T]) -> T {
    pool[random::below(pool.len())]
}

/// log2 of the number of strings of length n over a pool of `pool` characters that contain at
/// least one character of each (disjoint) required set (inclusion–exclusion).
fn log2_count_with_required(n: usize, pool: usize, required: &[usize]) -> f32 {
    let p = pool as f64;
    let mut sum = 0f64;
    for mask in 0u32..(1 << required.len()) {
        let removed: usize = (0..required.len())
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| required[i])
            .sum();
        let sign = if mask.count_ones() % 2 == 0 { 1.0 } else { -1.0 };
        sum += sign * ((p - removed as f64) / p).powi(n as i32);
    }
    (n as f64 * p.log2() + sum.max(f64::MIN_POSITIVE).log2()) as f32
}

/// Uniform over all strings of length n from `pool` that contain each required set
/// (rejection sampling, as BuiltCharRecipe::success_probability suggests).
fn sample_with_required(n: usize, pool: &[char], required: &[Vec<char>]) -> String {
    loop {
        let s: Vec<char> = (0..n).map(|_| pick(pool)).collect();
        if required.iter().all(|set| s.iter().any(|c| set.contains(c))) {
            return s.into_iter().collect();
        }
    }
}

/// Generate a password and the entropy (bits) it was drawn with.
pub fn generate(s: &GeneratorSettings) -> (String, f32) {
    let n = s.size();
    match s.kind {
        GenType::Pin => {
            let digits: Vec<char> = DIGITS.chars().collect();
            let p: String = (0..n).map(|_| pick(&digits)).collect();
            (p, n as f32 * 10f32.log2())
        }
        GenType::Random => {
            let mut pool = without_look_alike(&format!("{UPPER}{LOWER}"));
            let mut required: Vec<Vec<char>> = Vec::new();
            if s.include_numbers {
                let d = without_look_alike(DIGITS);
                pool.extend(&d);
                required.push(d);
            }
            if s.include_symbols {
                let y: Vec<char> = SYMBOLS.chars().collect();
                pool.extend(&y);
                required.push(y);
            }
            let sizes: Vec<usize> = required.iter().map(|r| r.len()).collect();
            let bits = log2_count_with_required(n, pool.len(), &sizes);
            (sample_with_required(n, &pool, &required), bits)
        }
        GenType::Memorable => {
            let syl;
            let list: Vec<&str> = if !s.full_words {
                syl = syllables();
                syl.iter().map(|x| x.as_str()).collect()
            } else {
                match s.language {
                    WordLanguage::Italiano => WORDS_IT.to_vec(),
                    WordLanguage::English => WORDS.to_vec(),
                }
            };
            let mut parts: Vec<String> = (0..n).map(|_| pick(&list).to_string()).collect();
            let mut bits = n as f32 * (list.len() as f32).log2();
            if s.capitalize {
                // one randomly chosen word is capitalised: + log2(n) bits (which of the n words)
                let i = random::below(parts.len());
                let mut c = parts[i].chars();
                if let Some(f) = c.next() {
                    parts[i] = f.to_uppercase().collect::<String>() + c.as_str();
                }
                bits += (n as f32).log2();
            }
            let m = n - 1;
            let seps: Vec<char> = match s.separator.fixed() {
                Some(c) => vec![c; m],
                None => {
                    let digits: Vec<char> = DIGITS.chars().collect();
                    if s.separator == Separator::Numbers {
                        bits += m as f32 * 10f32.log2();
                        (0..m).map(|_| pick(&digits)).collect()
                    } else {
                        // numbers and symbols, each required at least once (sites that demand both then accept it)
                        let symbols: Vec<char> = SYMBOLS.chars().collect();
                        let mut pool = digits.clone();
                        pool.extend(&symbols);
                        bits += log2_count_with_required(m, pool.len(), &[digits.len(), symbols.len()]);
                        sample_with_required(m, &pool, &[digits, symbols]).chars().collect()
                    }
                }
            };
            let mut out = String::new();
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    out.push(seps[i - 1]);
                }
                out.push_str(p);
            }
            (out, bits)
        }
    }
}

/// The same for a site, whose field takes `max` characters at most: never a PIN, and random characters where the words
/// would not fit. `s` is left as what was used.
pub fn generate_within(s: &mut GeneratorSettings, max: usize) -> (String, f32) {
    if s.kind == GenType::Memorable {
        let made = generate(s);
        if made.0.chars().count() <= max {
            return made;
        }
    }
    s.kind = GenType::Random;
    s.characters = s.size().min(max);
    generate(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_password_for_a_site_fits_its_field() {
        for kind in [GenType::Random, GenType::Memorable, GenType::Pin] {
            for max in [8, 12, 500] {
                let mut s = GeneratorSettings {
                    kind,
                    words: 10,
                    ..Default::default()
                };
                let (p, _) = generate_within(&mut s, max);
                assert!((8..=max).contains(&p.chars().count()), "{kind:?} {max}: {p}");
                assert!(s.kind != GenType::Pin && s.size() <= max);
            }
        }
    }
    #[test]
    fn ranges() {
        let mut s = GeneratorSettings {
            characters: 500,
            ..Default::default()
        };
        let (p, _) = generate(&s);
        assert_eq!(p.chars().count(), 100);
        assert!(p.chars().any(|c| c.is_ascii_digit()));
        assert!(!p.chars().any(|c| LOOK_ALIKE.contains(c)));
        s.kind = GenType::Pin;
        s.pin = 1;
        assert_eq!(generate(&s).0.len(), 3);
        s.kind = GenType::Memorable;
        s.words = 4;
        assert_eq!(generate(&s).0.split('-').count(), 4);
        s.separator = Separator::NumbersAndSymbols;
        let (p, _) = generate(&s);
        assert!(p.chars().any(|c| c.is_ascii_digit()) && p.chars().any(|c| SYMBOLS.contains(c)));
    }
    #[test]
    fn default_strength() {
        // 20 chars over 48 letters + 7 digits with a digit required: ~115 bits
        let (_, bits) = generate(&GeneratorSettings::default());
        assert!(bits > 110.0 && bits < 120.0, "{bits}");
        assert_eq!(strength_from_bits(bits).0, Strength::Fantastic);
    }
}
