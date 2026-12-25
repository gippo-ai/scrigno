//! Random values: every one in the program that guards something comes from here, and from the operating system.
//!
//! The system's generator is the only source (`getrandom`, behind `rand`): no generator of our own is seeded
//! and kept in memory. If the system cannot give random bytes there is nothing safe to fall back on, so that is
//! a panic, never a weaker value.

use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;
use rand::{Rng, RngExt};

/// Fill `buf` with random bytes.
pub fn fill(buf: &mut [u8]) {
    UnwrapErr(SysRng).fill_bytes(buf);
}

/// A number from `0` to `n - 1`, each equally likely (`rand`'s `unbiased` feature: without it a range that is not
/// a power of two would be very slightly uneven). `n` must not be zero.
pub fn below(n: usize) -> usize {
    UnwrapErr(SysRng).random_range(0..n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_filled_and_differ_from_one_call_to_the_next() {
        let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
        fill(&mut a);
        fill(&mut b);
        assert_ne!(a, [0u8; 32]);
        assert_ne!(a, b);
    }

    #[test]
    fn a_number_stays_in_its_range_and_reaches_all_of_it() {
        assert_eq!(below(1), 0);
        let mut seen = [0u32; 7];
        for _ in 0..7000 {
            seen[below(7)] += 1;
        }
        // each value is expected 1000 times; 700 to 1300 is more than nine standard deviations either way
        assert!(seen.iter().all(|n| (700..=1300).contains(n)), "{seen:?}");
    }
}
