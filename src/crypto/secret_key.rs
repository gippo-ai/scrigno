//! The Secret Key: a 128-bit device-independent secret that is mixed into the unlock key, so a stolen
//! vault file cannot be attacked with the master password alone.

use rand::RngCore;
use rand::rngs::OsRng;

/// Secret Key alphabet (no 0, 1, I, O, U).
pub const SECRET_KEY_ALPHABET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTVWXYZ";
/// Secret Key version prefix.
pub const SECRET_KEY_VERSION: &str = "A3";

/// A random 6-character account id (the first block of the Secret Key).
pub fn new_account_id() -> String {
    random_chars(6)
}

/// A Secret Key: "A3-AAAAAA-XXXXXX-XXXXX-XXXXX-XXXXX-XXXXX" (6 account id chars + 26 random).
pub fn new_secret_key(account_id: &str) -> String {
    let r = random_chars(26);
    format!(
        "{}-{}-{}-{}-{}-{}-{}",
        SECRET_KEY_VERSION,
        account_id,
        &r[0..6],
        &r[6..11],
        &r[11..16],
        &r[16..21],
        &r[21..26]
    )
}

fn random_chars(n: usize) -> String {
    let mut out = String::with_capacity(n);
    let alpha = SECRET_KEY_ALPHABET.len() as u32;
    while out.len() < n {
        let mut b = [0u8; 1];
        OsRng.fill_bytes(&mut b);
        // rejection sampling to avoid bias
        let v = b[0] as u32;
        if v < 256 - (256 % alpha) {
            out.push(SECRET_KEY_ALPHABET[(v % alpha) as usize] as char);
        }
    }
    out
}

/// Strip dashes/spaces, upper-case. Returns None when the shape is wrong.
pub fn normalize_secret_key(input: &str) -> Option<String> {
    let s: String = input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    if s.len() != 34 || !s.starts_with(SECRET_KEY_VERSION) {
        return None;
    }
    if !s[2..].bytes().all(|b| SECRET_KEY_ALPHABET.contains(&b)) {
        return None;
    }
    Some(s)
}

pub fn format_secret_key(norm: &str) -> String {
    // `norm` comes from `normalize_secret_key` (ASCII); anything else is returned untouched, never sliced
    if norm.len() != 34 || !norm.is_ascii() {
        return norm.to_string();
    }
    format!(
        "{}-{}-{}-{}-{}-{}-{}",
        &norm[0..2],
        &norm[2..8],
        &norm[8..14],
        &norm[14..19],
        &norm[19..24],
        &norm[24..29],
        &norm[29..34]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let id = new_account_id();
        let sk = new_secret_key(&id);
        let n = normalize_secret_key(&sk).unwrap();
        assert_eq!(format_secret_key(&n), sk);
        assert_eq!(&n[2..8], id);
    }

    #[test]
    fn rejects_wrong_shapes() {
        assert!(normalize_secret_key("A3-short").is_none());
        // 0, 1, I, O and U are not in the alphabet
        assert!(normalize_secret_key("A3-000000-000000-00000-00000-00000-00000").is_none());
        assert!(normalize_secret_key("B3-AAAAAA-AAAAAA-AAAAA-AAAAA-AAAAA-AAAAA").is_none());
    }

    mod hostile_input {
        use super::super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn normalizing_never_panics(s in any::<String>()) {
                if let Some(n) = normalize_secret_key(&s) {
                    prop_assert_eq!(n.len(), 34);
                    prop_assert_eq!(normalize_secret_key(&format_secret_key(&n)), Some(n));
                }
                let _ = format_secret_key(&s);
            }
        }
    }
}
