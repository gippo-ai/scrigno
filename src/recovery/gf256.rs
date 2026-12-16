//! Arithmetic in GF(2^8), the field Shamir's scheme works in here: bytes as polynomials over GF(2), modulo the AES
//! polynomial x^8 + x^4 + x^3 + x + 1 (0x11b). Addition is XOR. Multiplication and inversion run the same steps
//! whatever the values, since the values are secret shares.

/// a × b.
pub fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0u8;
    for _ in 0..8 {
        // add `a` when the low bit of `b` is set, without branching on it
        product ^= a & 0u8.wrapping_sub(b & 1);
        // double `a`, reducing by the field polynomial when the top bit falls off
        let carry = a >> 7;
        a = (a << 1) ^ (0x1b & 0u8.wrapping_sub(carry));
        b >>= 1;
    }
    product
}

/// The inverse of `a`: a^254, since a^255 = 1 for every non-zero element. `inv(0)` is 0 and must not be relied on.
pub fn inv(a: u8) -> u8 {
    // 254 = 0b1111_1110: square and multiply, the same sequence for every input
    let mut result = 1u8;
    let mut base = a;
    let mut exp = 254u8;
    for _ in 0..8 {
        let multiplied = mul(result, base);
        // keep `multiplied` only when this bit of the exponent is set
        let mask = 0u8.wrapping_sub(exp & 1);
        result = (multiplied & mask) | (result & !mask);
        base = mul(base, base);
        exp >>= 1;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_products_from_the_aes_specification() {
        // FIPS-197 section 4.2: {57} • {83} = {c1}, and the worked example {57} • {13} = {fe}
        assert_eq!(mul(0x57, 0x83), 0xc1);
        assert_eq!(mul(0x57, 0x13), 0xfe);
        // the classic inverse pair {53} • {ca} = {01}
        assert_eq!(mul(0x53, 0xca), 0x01);
        assert_eq!(inv(0x53), 0xca);
    }

    #[test]
    fn multiplication_is_a_field() {
        for a in 0..=255u8 {
            assert_eq!(mul(a, 0), 0);
            assert_eq!(mul(a, 1), a);
            if a != 0 {
                assert_eq!(mul(a, inv(a)), 1, "inverse of {a:#04x}");
            }
        }
        // commutative, associative and distributive over a spread of values
        for a in (0..=255u8).step_by(7) {
            for b in (0..=255u8).step_by(11) {
                assert_eq!(mul(a, b), mul(b, a));
                for c in (0..=255u8).step_by(13) {
                    assert_eq!(mul(mul(a, b), c), mul(a, mul(b, c)));
                    assert_eq!(mul(a, b ^ c), mul(a, b) ^ mul(a, c));
                }
            }
        }
    }
}
