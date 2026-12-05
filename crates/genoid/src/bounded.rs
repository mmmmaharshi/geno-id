//! Exact bounded draws (Lemire multiply-high with rejection).

use crate::rng::Entropy;

/// Uniform integer in [0, n); exact for every n > 0.
///
/// Lemire's multiply-high method with the rejection zone. The result is
/// exactly uniform, not merely low-bias: every residue has probability
/// 1/n because rejected draws are not used.
pub fn bounded_u64<E: Entropy + ?Sized>(entropy: &mut E, n: u64) -> u64 {
    assert!(n > 0, "bounded_u64: bound must be positive");
    if n == 1 {
        return 0;
    }
    let mut x = entropy.next_u64();
    let mut m = (x as u128) * (n as u128);
    let mut low = m as u64;
    if low < n {
        let threshold = n.wrapping_neg() % n;
        while low < threshold {
            x = entropy.next_u64();
            m = (x as u128) * (n as u128);
            low = m as u64;
        }
    }
    (m >> 64) as u64
}

/// Uniform integer in [0, n) for a 128-bit bound; exact for every n > 0.
///
/// Bounds up to u64::MAX use bounded_u64. Larger bounds use bit
/// rejection over the smallest covering mask, so the result is exact.
pub fn bounded_u128<E: Entropy + ?Sized>(entropy: &mut E, n: u128) -> u128 {
    assert!(n > 0, "bounded_u128: bound must be positive");
    if n <= u64::MAX as u128 {
        return bounded_u64(entropy, n as u64) as u128;
    }
    let bits = 128 - (n - 1).leading_zeros();
    let mask = if bits == 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    };
    loop {
        let x = entropy.next_u128() & mask;
        if x < n {
            return x;
        }
    }
}
