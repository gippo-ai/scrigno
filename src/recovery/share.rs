//! The text form of a share, with enough around the data to catch mistakes, and the two operations built on it:
//! `create` (split a Secret Key into shares) and `recover` (put it back from shares typed or pasted in).
//!
//! A share reads `SQ1-` followed by groups of six base32 letters and digits. Behind them are a version, a set id (so
//! shares of different sets are not mixed), the threshold and total, this share's number, the share data, and a
//! four-byte check of all of that, so a mistyped character is reported and not turned into a wrong key.

use super::shamir::{self, Point};
use crate::crypto::normalize_secret_key;
use data_encoding::BASE32_NOPAD;
use rand::RngCore;
use rand::rngs::OsRng;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const VERSION: u8 = 1;
const PREFIX: &str = "SQ1";
const GROUP: usize = 6;
/// Most shares one set can have. More is possible in the maths, but nobody keeps track of more.
pub const MAX_SHARES: u8 = 9;
/// Bytes before the share data (version, set id, threshold, total, index) and after it (the check).
const HEAD: usize = 1 + 3 + 1 + 1 + 1;
const CHECK: usize = 4;

#[derive(Debug, PartialEq, Eq)]
pub enum RecoveryError {
    /// The threshold or count is out of range, or the Secret Key is not one.
    BadParameters,
    /// Share number `n` (counting from 1 in the order given) is not a well-formed share.
    Unreadable(usize),
    /// Share number `n` fails its integrity check: a character was mistyped, or it is cut short.
    Damaged(usize),
    /// The shares come from different sets, or disagree on the threshold.
    MixedSets,
    /// The same share was given twice.
    Duplicate,
    /// Fewer shares than the set needs.
    NotEnough { have: usize, need: u8 },
    /// Enough shares, but they do not belong together.
    Inconsistent,
    /// The shares combined into something that is not a Secret Key.
    NotASecretKey,
}

impl RecoveryError {
    /// For the person, in the app's language.
    pub fn message(&self) -> String {
        match self {
            RecoveryError::BadParameters => tf!(
                "The threshold must be at least 2 and no more than the number of shares, which is at most {MAX_SHARES}",
                "La soglia deve essere almeno 2 e non superiore al numero di quote, che al massimo è {MAX_SHARES}"
            ),
            RecoveryError::Unreadable(n) => tf!(
                "Share {n} does not look like a Scrigno share (SQ1-…)",
                "La quota {n} non ha la forma di una quota di Scrigno (SQ1-…)"
            ),
            RecoveryError::Damaged(n) => tf!(
                "Share {n} fails its integrity check: a character is wrong or something is missing",
                "La quota {n} non supera il controllo di integrità: c'è un carattere sbagliato o manca qualcosa"
            ),
            RecoveryError::MixedSets => t!(
                "These shares belong to different sets: use shares made together",
                "Queste quote appartengono a insiemi diversi: usa quote create insieme"
            )
            .into(),
            RecoveryError::Duplicate => t!("Two of the shares are the same", "Due delle quote sono la stessa").into(),
            RecoveryError::NotEnough { have, need } => tf!(
                "At least {need} shares are needed, you have {have}",
                "Servono almeno {need} quote, ne hai {have}"
            ),
            RecoveryError::Inconsistent => t!(
                "The shares do not agree with each other",
                "Le quote non sono coerenti tra loro"
            )
            .into(),
            RecoveryError::NotASecretKey => t!(
                "The shares do not rebuild a valid Secret Key",
                "Le quote non ricostruiscono una Secret Key valida"
            )
            .into(),
        }
    }
}

/// One decoded share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub set: [u8; 3],
    pub threshold: u8,
    pub total: u8,
    pub index: u8,
    data: Vec<u8>,
}

impl Drop for Share {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.data);
    }
}

fn check(bytes: &[u8]) -> [u8; CHECK] {
    let digest = Sha256::new()
        .chain_update(b"scrigno/share/v1")
        .chain_update(bytes)
        .finalize();
    digest[..CHECK]
        .try_into()
        .expect("a SHA-256 digest is longer than 4 bytes")
}

impl Share {
    pub fn encode(&self) -> String {
        let mut bytes = Vec::with_capacity(HEAD + self.data.len() + CHECK);
        bytes.extend_from_slice(&[
            VERSION, self.set[0], self.set[1], self.set[2], self.threshold, self.total, self.index,
        ]);
        bytes.extend_from_slice(&self.data);
        let tail = check(&bytes);
        bytes.extend_from_slice(&tail);
        let text = BASE32_NOPAD.encode(&bytes);
        let groups: Vec<&str> = text
            .as_bytes()
            .chunks(GROUP)
            .map(|c| std::str::from_utf8(c).unwrap_or(""))
            .collect();
        format!("{PREFIX}-{}", groups.join("-"))
    }

    /// Read a share from its text. `None` for text that is not shaped like one, `Some(Err(()))` when the shape is right
    /// and the check fails.
    fn decode(text: &str) -> Result<Share, Decode> {
        let text = text.trim();
        let body = text
            .get(..PREFIX.len())
            .filter(|p| p.eq_ignore_ascii_case(PREFIX))
            .and_then(|_| text.get(PREFIX.len()..))
            .filter(|rest| rest.starts_with(|c: char| c == '-' || c.is_whitespace()))
            .ok_or(Decode::Shape)?;
        let letters: String = body
            .chars()
            .filter(|c| *c != '-' && !c.is_whitespace())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        let bytes = BASE32_NOPAD.decode(letters.as_bytes()).map_err(|_| Decode::Shape)?;
        if bytes.len() < HEAD + 1 + CHECK {
            return Err(Decode::Shape);
        }
        let (body, tail) = bytes.split_at(bytes.len() - CHECK);
        if check(body) != tail || body[0] != VERSION {
            return Err(Decode::Check);
        }
        let (threshold, total, index) = (body[4], body[5], body[6]);
        if !(2..=total).contains(&threshold) || total > MAX_SHARES || !(1..=total).contains(&index) {
            return Err(Decode::Check);
        }
        Ok(Share {
            set: [body[1], body[2], body[3]],
            threshold,
            total,
            index,
            data: body[HEAD..].to_vec(),
        })
    }
}

enum Decode {
    /// Not shaped like a share at all.
    Shape,
    /// Shaped like one, but its check fails.
    Check,
}

/// A set of shares made together.
#[derive(Debug)]
pub struct ShareSet {
    pub set: [u8; 3],
    /// The shares as text, in order; share `i + 1` is `shares[i]`.
    pub shares: Vec<String>,
}

/// Split a Secret Key into `count` shares, any `threshold` of which recover it.
pub fn create(secret_key: &str, threshold: u8, count: u8) -> Result<ShareSet, RecoveryError> {
    let norm = normalize_secret_key(secret_key).ok_or(RecoveryError::BadParameters)?;
    if count > MAX_SHARES {
        return Err(RecoveryError::BadParameters);
    }
    let points = shamir::split(norm.as_bytes(), threshold, count).map_err(|_| RecoveryError::BadParameters)?;
    let mut set = [0u8; 3];
    OsRng.fill_bytes(&mut set);
    let shares = points
        .into_iter()
        .map(|p| {
            Share {
                set,
                threshold,
                total: count,
                index: p.x,
                data: p.y.clone(),
            }
            .encode()
        })
        .collect();
    Ok(ShareSet { set, shares })
}

/// The shares found in text a person pasted. A line is read as a share when, from `SQ1` to its end, it holds only
/// letters, the digits 2 to 7, dashes and spaces (so a share broken up with spaces still counts); otherwise the first
/// word starting with `SQ1-` is taken. Prose (a note saved with a share, a heading) is ignored.
pub fn find_shares(text: &str) -> Vec<String> {
    /// Shorter than any real share: a stray "SQ1" in a sentence is not one.
    const MIN_LEN: usize = 24;
    let mut found = Vec::new();
    for line in text.lines() {
        // upper-casing ASCII keeps every byte offset, so `pos` indexes `line` itself
        let Some(pos) = line.to_ascii_uppercase().find(PREFIX) else {
            continue;
        };
        let Some(rest) = line.get(pos..) else { continue };
        let rest = rest.trim();
        // the prefix itself holds a digit (the version) that the body may not
        let share_like = rest.get(PREFIX.len()..).is_some_and(|body| {
            body.chars()
                .all(|c| c.is_ascii_alphabetic() || ('2'..='7').contains(&c) || c == '-' || c == ' ')
        });
        if share_like && rest.len() >= MIN_LEN {
            found.push(rest.to_string());
        } else if let Some(word) = rest
            .split_whitespace()
            .next()
            .filter(|w| w.len() >= MIN_LEN && w.as_bytes().get(PREFIX.len()) == Some(&b'-'))
        {
            found.push(word.to_string());
        }
    }
    found
}

/// Put the Secret Key back together from shares (as text). The result is the normalised Secret Key.
pub fn recover(texts: &[String]) -> Result<Zeroizing<String>, RecoveryError> {
    let mut shares = Vec::with_capacity(texts.len());
    for (i, text) in texts.iter().enumerate() {
        shares.push(Share::decode(text).map_err(|e| match e {
            Decode::Shape => RecoveryError::Unreadable(i + 1),
            Decode::Check => RecoveryError::Damaged(i + 1),
        })?);
    }
    let first = shares.first().ok_or(RecoveryError::NotEnough { have: 0, need: 2 })?;
    if shares.iter().any(|s| {
        s.set != first.set
            || s.threshold != first.threshold
            || s.total != first.total
            || s.data.len() != first.data.len()
    }) {
        return Err(RecoveryError::MixedSets);
    }
    if shares.len() < first.threshold as usize {
        return Err(RecoveryError::NotEnough {
            have: shares.len(),
            need: first.threshold,
        });
    }
    let points: Vec<Point> = shares
        .iter()
        .map(|s| Point {
            x: s.index,
            y: s.data.clone(),
        })
        .collect();
    let secret = shamir::combine(&points, first.threshold).map_err(|e| match e {
        shamir::Error::Malformed => RecoveryError::Duplicate,
        shamir::Error::NotEnough => RecoveryError::NotEnough {
            have: shares.len(),
            need: first.threshold,
        },
        shamir::Error::Inconsistent => RecoveryError::Inconsistent,
        shamir::Error::BadParameters => RecoveryError::BadParameters,
    })?;
    let text = Zeroizing::new(String::from_utf8(secret.to_vec()).map_err(|_| RecoveryError::NotASecretKey)?);
    normalize_secret_key(&text)
        .map(Zeroizing::new)
        .ok_or(RecoveryError::NotASecretKey)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{new_account_id, new_secret_key};
    use proptest::prelude::*;

    fn secret() -> (String, String) {
        let sk = new_secret_key(&new_account_id());
        let norm = normalize_secret_key(&sk).unwrap();
        (sk, norm)
    }

    #[test]
    fn a_secret_key_comes_back_from_any_enough_shares() {
        let (sk, norm) = secret();
        let set = create(&sk, 3, 5).unwrap();
        assert_eq!(set.shares.len(), 5);
        assert!(
            set.shares.iter().all(|s| s.starts_with("SQ1-") && !s.contains(' ')),
            "{:?}",
            set.shares[0]
        );
        let pick = |idx: &[usize]| idx.iter().map(|&i| set.shares[i].clone()).collect::<Vec<_>>();
        for idx in [[0, 1, 2], [2, 3, 4], [0, 2, 4], [1, 3, 4]] {
            assert_eq!(recover(&pick(&idx)).unwrap().as_str(), norm);
        }
        assert_eq!(recover(&set.shares).unwrap().as_str(), norm, "all five");
    }

    #[test]
    fn fewer_than_the_threshold_say_how_many_are_missing() {
        let (sk, _) = secret();
        let set = create(&sk, 3, 5).unwrap();
        assert_eq!(
            recover(&set.shares[..2]),
            Err(RecoveryError::NotEnough { have: 2, need: 3 })
        );
        assert_eq!(recover(&[]), Err(RecoveryError::NotEnough { have: 0, need: 2 }));
        let message = recover(&set.shares[..2]).unwrap_err().message();
        assert!(message.contains('3') && message.contains('2'), "{message}");
    }

    #[test]
    fn shares_of_different_sets_are_not_mixed() {
        let (sk, _) = secret();
        let (a, b) = (create(&sk, 2, 3).unwrap(), create(&sk, 2, 3).unwrap());
        assert_ne!(a.set, b.set);
        assert_eq!(
            recover(&[a.shares[0].clone(), b.shares[1].clone()]),
            Err(RecoveryError::MixedSets)
        );
        // the same share twice
        assert_eq!(
            recover(&[a.shares[0].clone(), a.shares[0].clone()]),
            Err(RecoveryError::Duplicate)
        );
    }

    #[test]
    fn no_single_mistyped_character_gets_through() {
        let (sk, _) = secret();
        let set = create(&sk, 2, 3).unwrap();
        let good = &set.shares[0];
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
        let body = PREFIX.len() + 1;
        for pos in body..good.len() {
            if good.as_bytes()[pos] == b'-' {
                continue;
            }
            for &c in alphabet {
                if c == good.as_bytes()[pos] {
                    continue;
                }
                let mut bad = good.clone().into_bytes();
                bad[pos] = c;
                let bad = String::from_utf8(bad).unwrap();
                assert!(Share::decode(&bad).is_err(), "{bad} was accepted");
            }
        }
        // a dropped character, a repeated one and a swap of neighbours
        let dropped = format!("{}{}", &good[..20], &good[21..]);
        assert!(Share::decode(&dropped).is_err());
        let swapped = {
            let mut b = good.clone().into_bytes();
            b.swap(20, 21);
            String::from_utf8(b).unwrap()
        };
        assert!(
            b"-".contains(&good.as_bytes()[20])
                || good.as_bytes()[20] == good.as_bytes()[21]
                || Share::decode(&swapped).is_err()
        );
    }

    #[test]
    fn shares_are_read_in_whatever_case_and_spacing_they_were_copied() {
        let (sk, norm) = secret();
        let set = create(&sk, 2, 3).unwrap();
        let loud = set.shares[0].to_lowercase();
        let spaced = set.shares[1].replace('-', " - ");
        assert_eq!(recover(&[loud, spaced]).unwrap().as_str(), norm);
    }

    #[test]
    fn shares_are_found_in_a_pasted_file() {
        let (sk, norm) = secret();
        let set = create(&sk, 2, 3).unwrap();
        let pasted = format!(
            "Quota 1 di 3 (servono 2)\n{}\n\nconservala bene.\nQuota 3:\n  {}  \nSQ1\nSQ1x\n",
            set.shares[0], set.shares[2]
        );
        let found = find_shares(&pasted);
        assert_eq!(found, vec![set.shares[0].clone(), set.shares[2].clone()]);
        assert_eq!(recover(&found).unwrap().as_str(), norm);

        // a share written out with spaces, or after a label on the same line, is still found
        let spaced = format!(
            "Quota 2: {}\nsq1 - {}",
            set.shares[1].replace('-', " "),
            set.shares[0][4..].replace('-', " - ")
        );
        assert_eq!(find_shares(&spaced).len(), 2, "{spaced}");
        assert_eq!(recover(&find_shares(&spaced)).unwrap().as_str(), norm);
    }

    #[test]
    fn unreadable_and_forged_shares_are_reported_by_position() {
        let (sk, _) = secret();
        let set = create(&sk, 2, 3).unwrap();
        assert_eq!(
            recover(&[set.shares[0].clone(), "not a share".into()]),
            Err(RecoveryError::Unreadable(2))
        );
        assert_eq!(
            recover(&["SQ1-AAAAAA".into(), set.shares[0].clone()]),
            Err(RecoveryError::Unreadable(1))
        );
        let mut damaged = set.shares[1].clone().into_bytes();
        let at = damaged.len() - 3;
        damaged[at] = if damaged[at] == b'A' { b'B' } else { b'A' };
        assert_eq!(
            recover(&[set.shares[0].clone(), String::from_utf8(damaged).unwrap()]),
            Err(RecoveryError::Damaged(2))
        );
    }

    #[test]
    fn parameters_and_inputs_are_checked() {
        let (sk, _) = secret();
        assert_eq!(create("not a key", 2, 3).unwrap_err(), RecoveryError::BadParameters);
        assert_eq!(create(&sk, 1, 3).unwrap_err(), RecoveryError::BadParameters);
        assert_eq!(create(&sk, 4, 3).unwrap_err(), RecoveryError::BadParameters);
        assert_eq!(
            create(&sk, 2, MAX_SHARES + 1).unwrap_err(),
            RecoveryError::BadParameters
        );
        assert!(create(&sk, 2, MAX_SHARES).is_ok());
    }

    #[test]
    fn a_share_does_not_contain_the_secret_key() {
        let (sk, norm) = secret();
        let set = create(&sk, 2, 3).unwrap();
        for s in &set.shares {
            let plain = s.replace('-', "");
            assert!(!plain.contains(&norm[2..]) && !s.contains(&norm[8..]));
        }
    }

    proptest! {
        #[test]
        fn recover_never_panics(texts in prop::collection::vec(any::<String>(), 0..5)) {
            let _ = recover(&texts);
            let _ = find_shares(&texts.join(" "));
        }

        #[test]
        fn recover_with_share_shaped_garbage_never_panics(body in "[A-Z2-7-]{0,120}") {
            let _ = recover(&[format!("SQ1-{body}")]);
        }
    }
}
