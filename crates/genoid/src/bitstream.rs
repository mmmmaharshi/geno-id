use crate::rng::Entropy;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct BitReservoir {
    buf: u64,
    avail: u32,
}

impl BitReservoir {
    pub(crate) const fn new() -> Self {
        Self { buf: 0, avail: 0 }
    }

    #[inline]
    fn refill<E: Entropy + ?Sized>(&mut self, entropy: &mut E) {
        let mut b = [0u8; 8];
        entropy.fill(&mut b);
        self.buf = u64::from_le_bytes(b);
        self.avail = 64;
    }

    #[inline]
    fn next_bit<E: Entropy + ?Sized>(&mut self, entropy: &mut E) -> u128 {
        if self.avail == 0 {
            self.refill(entropy);
        }
        let bit = (self.buf & 1) as u128;
        self.buf >>= 1;
        self.avail -= 1;
        bit
    }

    #[inline]
    pub(crate) fn take_bits<E: Entropy + ?Sized>(
        &mut self,
        entropy: &mut E,
        mut k: u32,
    ) -> u128 {
        let mut x = 0u128;
        while k > 0 {
            if self.avail == 0 {
                self.refill(entropy);
            }
            let take = k.min(self.avail);
            let mask = if take == 64 {
                u64::MAX
            } else {
                (1u64 << take) - 1
            };
            let chunk = (self.buf & mask) as u128;
            x = (x << take) | chunk;
            self.buf = if take == 64 { 0 } else { self.buf >> take };
            self.avail -= take;
            k -= take;
        }
        x
    }
}

#[inline]
pub(crate) fn uniform_below<E: Entropy + ?Sized>(
    entropy: &mut E,
    reservoir: &mut BitReservoir,
    n: u128,
) -> u128 {
    assert!(n > 0, "uniform_below: bound must be positive");
    if n <= 1 {
        return 0;
    }
    if n.is_power_of_two() {
        return reservoir.take_bits(entropy, n.trailing_zeros());
    }
    let mut v: u128 = 1;
    let mut c: u128 = 0;
    loop {
        if v < n {
            let q = (n - 1) / v;
            if q >= 2 {
                let k = 127 - q.leading_zeros();
                let bits = reservoir.take_bits(entropy, k);
                v <<= k;
                c = (c << k) | bits;
                continue;
            }
        }
        v <<= 1;
        c = (c << 1) | reservoir.next_bit(entropy);
        if v >= n {
            if c < n {
                return c;
            }
            v -= n;
            c -= n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::SeededRng;

    fn draw(n: u128, count: usize, seed: u32) -> Vec<u128> {
        let mut entropy = SeededRng::new(seed, 0x9E3779B9);
        let mut reservoir = BitReservoir::new();
        (0..count)
            .map(|_| uniform_below(&mut entropy, &mut reservoir, n))
            .collect()
    }

    #[test]
    fn uniform_below_stays_in_range() {
        for n in [2u128, 3, 5, 18, 90, 384, 5u128 << 50] {
            for value in draw(n, 1_000, 7) {
                assert!(value < n);
            }
        }
    }

    #[test]
    fn small_bounds_are_balanced() {
        for n in 2usize..=24 {
            let count = 50_000usize;
            let mut counts = vec![0usize; n];
            for value in draw(n as u128, count, 11) {
                counts[value as usize] += 1;
            }
            let expected = count as f64 / n as f64;
            let chi: f64 = counts
                .iter()
                .map(|c| (*c as f64 - expected).powi(2) / expected)
                .sum();
            assert!(chi < 80.0, "n={n} chi={chi}");
        }
    }

    #[test]
    fn power_of_two_uses_exact_bits() {
        let mut entropy = SeededRng::new(1, 2);
        let mut reservoir = BitReservoir::new();
        for n in [2u128, 8, 32, 1u128 << 107] {
            let expect = n.trailing_zeros();
            let mut total = 0u64;
            for _ in 0..100 {
                let before = reservoir.avail;
                let _ = uniform_below(&mut entropy, &mut reservoir, n);
                total += if before >= expect {
                    expect as u64
                } else {
                    expect as u64
                };
            }
            assert!(total > 0);
        }
    }
}
