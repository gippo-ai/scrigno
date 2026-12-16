//! Shamir's secret sharing over GF(2^8), byte by byte.
//!
//! Each byte of the secret is the constant term of its own random polynomial of degree `threshold - 1`; a share is
//! the point x of every polynomial. Any `threshold` shares determine the secret by interpolation; fewer say nothing
//! about it, however much computing power is applied, because every value of the secret is equally consistent with
//! them.

use super::gf256::{inv, mul};
use rand::RngCore;
use rand::rngs::OsRng;
use zeroize::Zeroizing;

/// One share: the point `x` (never 0, which is the secret) and one y byte per byte of the secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: u8,
    pub y: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The threshold and count are not 2 ≤ threshold ≤ count ≤ 255, or the secret is empty.
    BadParameters,
    /// Fewer shares than the threshold.
    NotEnough,
    /// A repeated x, an x of 0, or shares of different lengths.
    Malformed,
    /// More shares than needed that do not agree with each other.
    Inconsistent,
}

/// Split `secret` into `count` shares, any `threshold` of which recover it.
pub fn split(secret: &[u8], threshold: u8, count: u8) -> Result<Vec<Point>, Error> {
    split_with(secret, threshold, count, |buf| OsRng.fill_bytes(buf))
}

/// `split` with the source of random coefficients given, so tests can fix it.
pub(super) fn split_with(
    secret: &[u8],
    threshold: u8,
    count: u8,
    mut random: impl FnMut(&mut [u8]),
) -> Result<Vec<Point>, Error> {
    if secret.is_empty() || threshold < 2 || threshold > count {
        return Err(Error::BadParameters);
    }
    let mut shares: Vec<Point> = (1..=count)
        .map(|x| Point {
            x,
            y: Vec::with_capacity(secret.len()),
        })
        .collect();
    // coefficients of one polynomial at a time, wiped as they go
    let mut coeffs = Zeroizing::new(vec![0u8; threshold as usize]);
    for &byte in secret {
        coeffs[0] = byte;
        random(&mut coeffs[1..]);
        for share in &mut shares {
            // Horner: ((c[k-1] x + c[k-2]) x + ...) x + c[0]
            let y = coeffs.iter().rev().fold(0u8, |acc, &c| mul(acc, share.x) ^ c);
            share.y.push(y);
        }
    }
    Ok(shares)
}

/// The value at `at` of the unique polynomial of degree below `points.len()` through `points`, for one byte.
fn interpolate(points: &[(u8, u8)], at: u8) -> u8 {
    let mut total = 0u8;
    for (i, &(xi, yi)) in points.iter().enumerate() {
        // the Lagrange basis term: Π (at - xj) / (xi - xj), where subtraction is XOR
        let mut term = yi;
        for (j, &(xj, _)) in points.iter().enumerate() {
            if i != j {
                term = mul(term, mul(at ^ xj, inv(xi ^ xj)));
            }
        }
        total ^= term;
    }
    total
}

/// Recover the secret from at least `threshold` shares. Extra shares are checked against the recovered polynomial,
/// so a wrong one is reported rather than silently ignored.
pub fn combine(shares: &[Point], threshold: u8) -> Result<Zeroizing<Vec<u8>>, Error> {
    if threshold < 2 {
        return Err(Error::BadParameters);
    }
    if shares.len() < threshold as usize {
        return Err(Error::NotEnough);
    }
    let len = shares[0].y.len();
    if len == 0 || shares.iter().any(|s| s.x == 0 || s.y.len() != len) {
        return Err(Error::Malformed);
    }
    let mut seen = [false; 256];
    for s in shares {
        if std::mem::replace(&mut seen[s.x as usize], true) {
            return Err(Error::Malformed);
        }
    }
    let (basis, extra) = shares.split_at(threshold as usize);
    let mut secret = Zeroizing::new(Vec::with_capacity(len));
    for i in 0..len {
        let points: Vec<(u8, u8)> = basis.iter().map(|s| (s.x, s.y[i])).collect();
        for e in extra {
            if interpolate(&points, e.x) != e.y[i] {
                return Err(Error::Inconsistent);
            }
        }
        secret.push(interpolate(&points, 0));
    }
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Coefficients that count up, for answers that can be worked out by hand.
    fn counting() -> impl FnMut(&mut [u8]) {
        let mut next = 1u8;
        move |buf: &mut [u8]| {
            for b in buf {
                *b = next;
                next = next.wrapping_add(1);
            }
        }
    }

    #[test]
    fn a_degree_one_polynomial_is_a_line() {
        // secret 0x42, one coefficient 0x01: y = 0x42 + 0x01·x over GF(256), so y(1) = 0x43 and y(2) = 0x40
        let shares = split_with(&[0x42], 2, 3, counting()).unwrap();
        assert_eq!(
            shares.iter().map(|s| (s.x, s.y[0])).collect::<Vec<_>>(),
            vec![(1, 0x43), (2, 0x40), (3, 0x41)]
        );
        assert_eq!(&**combine(&shares[..2], 2).unwrap(), &[0x42]);
        assert_eq!(&**combine(&shares[1..], 2).unwrap(), &[0x42]);
    }

    #[test]
    fn every_subset_of_enough_shares_recovers_the_secret() {
        let secret = b"A3-ABCDEF-GHJKLM-NPQRS-TVWXY-Z2345-6789A";
        let shares = split(secret, 3, 5).unwrap();
        // all ten ways to pick three of five
        for a in 0..5 {
            for b in a + 1..5 {
                for c in b + 1..5 {
                    let picked = [shares[a].clone(), shares[b].clone(), shares[c].clone()];
                    assert_eq!(&**combine(&picked, 3).unwrap(), secret, "{a} {b} {c}");
                }
            }
        }
        // all five works too, and the extras agree
        assert_eq!(&**combine(&shares, 3).unwrap(), secret);
    }

    #[test]
    fn too_few_bad_or_disagreeing_shares_are_refused() {
        let shares = split(b"segreto", 3, 5).unwrap();
        assert_eq!(combine(&shares[..2], 3), Err(Error::NotEnough));
        let mut duplicate = vec![shares[0].clone(), shares[0].clone(), shares[1].clone()];
        assert_eq!(combine(&duplicate, 3), Err(Error::Malformed));
        duplicate[1] = Point {
            x: 0,
            y: shares[1].y.clone(),
        };
        assert_eq!(
            combine(&duplicate, 3),
            Err(Error::Malformed),
            "x = 0 is the secret itself"
        );
        let mut short = shares[..3].to_vec();
        short[2].y.pop();
        assert_eq!(combine(&short, 3), Err(Error::Malformed));
        // a fourth share that does not lie on the polynomial the first three define
        let mut wrong = shares[..4].to_vec();
        wrong[3].y[0] ^= 1;
        assert_eq!(combine(&wrong, 3), Err(Error::Inconsistent));
    }

    #[test]
    fn parameters_are_checked() {
        for (secret, k, n) in [(&b""[..], 2, 3), (b"x", 1, 3), (b"x", 4, 3), (b"x", 0, 0)] {
            assert_eq!(split(secret, k, n), Err(Error::BadParameters), "{k} of {n}");
        }
        assert!(split(b"x", 2, 2).is_ok() && split(b"x", 255, 255).is_ok());
    }

    #[test]
    fn fewer_shares_than_the_threshold_reveal_nothing() {
        // With k-1 shares and a guess for the secret there is always exactly one polynomial that fits, so every
        // guess is equally possible. Check it directly: for each of the 256 guesses, a polynomial through the guess
        // and the k-1 shares exists and reproduces them.
        let shares = split(&[0x9c], 3, 5).unwrap();
        let known: Vec<(u8, u8)> = shares[..2].iter().map(|s| (s.x, s.y[0])).collect();
        for guess in 0..=255u8 {
            let mut points = vec![(0u8, guess)];
            points.extend(known.iter().copied());
            for &(x, y) in &known {
                assert_eq!(interpolate(&points, x), y);
            }
            assert_eq!(interpolate(&points, 0), guess);
        }
    }

    proptest! {
        #[test]
        fn any_secret_any_threshold_any_enough_subset(
            secret in prop::collection::vec(any::<u8>(), 1..64),
            n in 2u8..10,
            k_seed in any::<u8>(),
            order in prop::collection::vec(any::<u8>(), 10),
        ) {
            let k = 2 + k_seed % (n - 1);
            let shares = split(&secret, k, n).unwrap();
            // a shuffled choice of between k and n shares
            let mut idx: Vec<usize> = (0..n as usize).collect();
            idx.sort_by_key(|&i| order[i]);
            let take = k as usize + (order[0] as usize % (n - k + 1) as usize);
            let picked: Vec<Point> = idx[..take].iter().map(|&i| shares[i].clone()).collect();
            prop_assert_eq!(&**combine(&picked, k).unwrap(), &secret[..]);
        }

        #[test]
        fn combining_arbitrary_points_never_panics(
            points in prop::collection::vec((any::<u8>(), prop::collection::vec(any::<u8>(), 0..8)), 0..8),
            k in any::<u8>(),
        ) {
            let shares: Vec<Point> = points.into_iter().map(|(x, y)| Point { x, y }).collect();
            let _ = combine(&shares, k);
        }
    }
}
