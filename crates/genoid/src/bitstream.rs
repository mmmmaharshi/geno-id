use crate::rng::Entropy;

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
    pub(crate) fn take_bits<E: Entropy + ?Sized>(&mut self, entropy: &mut E, mut k: u32) -> u128 {
        if k == 0 {
            return 0;
        }
        if self.avail == 0 {
            self.refill(entropy);
        }
        let take = k.min(self.avail);
        let mask = if take == 64 {
            u64::MAX
        } else {
            (1u64 << take) - 1
        };
        let mut x = (self.buf & mask) as u128;
        self.buf = if take == 64 { 0 } else { self.buf >> take };
        self.avail -= take;
        k -= take;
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
        if v == 1 {
            let k = 127 - (n - 1).leading_zeros();
            let bits = reservoir.take_bits(entropy, k);
            v <<= k;
            c = bits;
            continue;
        }
        if ((n - 1) >> 1) >= v {
            let q = (n - 1) / v;
            let k = 127 - q.leading_zeros();
            let bits = reservoir.take_bits(entropy, k);
            v <<= k;
            c = (c << k) | bits;
            continue;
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

/// Exact uniform draw that splits `n = odd * 2^s`: take `s` raw bits, then
/// run the FDR on the odd part. Entropy-optimal (`s + E(odd) = E(n)`), but it
/// consumes bits in a different order than `uniform_below`.
#[cfg(test)]
pub(crate) fn uniform_below_split<E: Entropy + ?Sized>(
    entropy: &mut E,
    reservoir: &mut BitReservoir,
    n: u128,
) -> u128 {
    assert!(n > 0, "uniform_below_split: bound must be positive");
    if n <= 1 {
        return 0;
    }
    let s = n.trailing_zeros();
    if s == 0 {
        return uniform_below(entropy, reservoir, n);
    }
    let low = reservoir.take_bits(entropy, s);
    let high = uniform_below(entropy, reservoir, n >> s);
    (high << s) | low
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::{Entropy, SeededRng};

    fn draw(n: u128, count: usize, seed: u32) -> Vec<u128> {
        let mut entropy = SeededRng::new(seed, 0x9E3779B9);
        let mut reservoir = BitReservoir::new();
        (0..count)
            .map(|_| uniform_below(&mut entropy, &mut reservoir, n))
            .collect()
    }

    struct BitScript {
        bits: u64,
        depth: u32,
        supplied: u64,
    }

    impl Entropy for BitScript {
        fn fill(&mut self, buf: &mut [u8]) {
            for (index, byte) in buf.iter_mut().enumerate() {
                let pos = self.supplied + (index as u64) * 8;
                *byte = if pos < u64::from(self.depth) {
                    let available = (u64::from(self.depth) - pos).min(8) as u32;
                    let mask = if available == 8 {
                        u8::MAX
                    } else {
                        (1u8 << available) - 1
                    };
                    ((self.bits >> pos) as u8) & mask
                } else {
                    0
                };
            }
            self.supplied += (buf.len() as u64) * 8;
        }
    }

    fn simulate_prefix(bits: u64, depth: u32, n: u128) -> Option<(u128, u32)> {
        if n <= 1 {
            return Some((0, 0));
        }
        if n.is_power_of_two() {
            let k = n.trailing_zeros();
            if k > depth {
                return None;
            }
            let mask = (1u64 << k) - 1;
            return Some(((bits & mask) as u128, k));
        }
        let mut v = 1u128;
        let mut c = 0u128;
        let mut pos = 0u32;
        loop {
            if v < n {
                let q = (n - 1) / v;
                if q >= 2 {
                    let k = 127 - q.leading_zeros();
                    if pos + k > depth {
                        return None;
                    }
                    let mask = (1u64 << k) - 1;
                    let chunk = ((bits >> pos) & mask) as u128;
                    pos += k;
                    v <<= k;
                    c = (c << k) | chunk;
                    continue;
                }
            }
            if pos >= depth {
                return None;
            }
            let bit = ((bits >> pos) & 1) as u128;
            pos += 1;
            v <<= 1;
            c = (c << 1) | bit;
            if v >= n {
                if c < n {
                    return Some((c, pos));
                }
                v -= n;
                c -= n;
            }
        }
    }

    #[test]
    fn exhaustive_prefixes_are_exact_and_optimal() {
        const BOUNDS: [u128; 15] = [2, 3, 5, 6, 7, 10, 12, 15, 17, 18, 90, 246, 258, 384, 3072];
        for n in BOUNDS {
            for depth in 1..=16u32 {
                let total = 1u64 << depth;
                let mut counts = vec![0u64; n as usize];
                let mut active = 0u64;
                for bits in 0..total {
                    match simulate_prefix(bits, depth, n) {
                        Some((outcome, consumed)) => {
                            let mut script = BitScript {
                                bits,
                                depth,
                                supplied: 0,
                            };
                            let mut reservoir = BitReservoir::new();
                            let actual = uniform_below(&mut script, &mut reservoir, n);
                            assert_eq!(actual, outcome, "n={n} depth={depth} bits={bits}");
                            let used = script.supplied - u64::from(reservoir.avail);
                            assert_eq!(
                                used,
                                u64::from(consumed),
                                "n={n} depth={depth} bits={bits}"
                            );
                            counts[actual as usize] += 1;
                        }
                        None => active += 1,
                    }
                }
                let floor = total / n as u64;
                let ceil = (total + n as u64 - 1) / n as u64;
                for (outcome, &count) in counts.iter().enumerate() {
                    assert!(
                        count == floor || count == ceil,
                        "n={n} depth={depth} outcome={outcome} count={count} floor={floor} ceil={ceil}"
                    );
                }
                assert_eq!(active, total % n as u64, "n={n} depth={depth}");
                let completed: u64 = counts.iter().sum();
                assert_eq!(completed + active, total, "n={n} depth={depth}");
            }
        }
    }

    struct CountingEntropy {
        inner: SeededRng,
        supplied: u64,
    }

    impl Entropy for CountingEntropy {
        fn fill(&mut self, buf: &mut [u8]) {
            self.inner.fill(buf);
            self.supplied += (buf.len() as u64) * 8;
        }
    }

    fn expected_bits(n: u128) -> f64 {
        let mut pow2_mod = 1 % n;
        let mut sum = 0.0f64;
        let mut weight = 1.0f64;
        for _ in 0..256 {
            sum += (pow2_mod as f64) * weight;
            pow2_mod = (pow2_mod * 2) % n;
            weight *= 0.5;
        }
        sum
    }

    #[test]
    fn mean_bits_matches_closed_form_and_h_plus_two() {
        for n in [
            2u128, 3, 5, 6, 7, 10, 12, 15, 17, 18, 90, 246, 258, 384, 3072,
        ] {
            let expected = expected_bits(n);
            let entropy_bound = (n as f64).log2();
            assert!(
                expected >= entropy_bound - 1e-12,
                "n={n} expected={expected} H={entropy_bound}"
            );
            assert!(
                expected < entropy_bound + 2.0,
                "n={n} expected={expected} H={entropy_bound}"
            );
            let samples = 200_000usize;
            let mut entropy = CountingEntropy {
                inner: SeededRng::new(31, 0x9E3779B9),
                supplied: 0,
            };
            let mut reservoir = BitReservoir::new();
            for _ in 0..samples {
                let value = uniform_below(&mut entropy, &mut reservoir, n);
                assert!(value < n);
            }
            let consumed = entropy.supplied - u64::from(reservoir.avail);
            let mean = consumed as f64 / samples as f64;
            assert!(
                (mean - expected).abs() < 0.03,
                "n={n} mean={mean} expected={expected}"
            );
        }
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

    struct ScriptedWords {
        words: [u64; 2],
        next: usize,
        supplied: u64,
    }

    impl Entropy for ScriptedWords {
        fn fill(&mut self, buf: &mut [u8]) {
            for chunk in buf.chunks_mut(8) {
                let word = self.words[self.next];
                chunk.copy_from_slice(&word.to_le_bytes()[..chunk.len()]);
                self.next += 1;
                self.supplied += (chunk.len() as u64) * 8;
            }
        }
    }

    #[test]
    fn power_of_two_consumes_exact_bits_and_carries_reservoir() {
        let w0: u64 = 0xFEDC_BA98_7654_3210;
        let w1: u64 = 0x0F1E_2D3C_4B5A_6978;
        let mut entropy = ScriptedWords {
            words: [w0, w1],
            next: 0,
            supplied: 0,
        };
        let mut reservoir = BitReservoir::new();
        assert_eq!(uniform_below(&mut entropy, &mut reservoir, 1), 0);
        assert_eq!(entropy.next, 0);
        assert_eq!(reservoir.avail, 0);
        assert_eq!(
            uniform_below(&mut entropy, &mut reservoir, 1u128 << 60),
            (w0 as u128) & ((1u128 << 60) - 1)
        );
        assert_eq!(reservoir.avail, 4);
        assert_eq!(
            uniform_below(&mut entropy, &mut reservoir, 1u128 << 3),
            u128::from((w0 >> 60) & 0x7)
        );
        assert_eq!(reservoir.avail, 1);
        assert_eq!(
            uniform_below(&mut entropy, &mut reservoir, 1u128 << 2),
            (u128::from((w0 >> 63) & 1) << 1) | u128::from(w1 & 1)
        );
        assert_eq!(reservoir.avail, 63);
        assert_eq!(
            uniform_below(&mut entropy, &mut reservoir, 1u128 << 8),
            u128::from((w1 >> 1) & 0xFF)
        );
        assert_eq!(reservoir.avail, 55);
        assert_eq!(entropy.next, 2);
        let consumed = entropy.supplied - u64::from(reservoir.avail);
        assert_eq!(consumed, 60 + 3 + 2 + 8);

        let mut entropy = ScriptedWords {
            words: [w0, w1],
            next: 0,
            supplied: 0,
        };
        let mut reservoir = BitReservoir::new();
        let value = uniform_below(&mut entropy, &mut reservoir, 1u128 << 107);
        assert_eq!(
            value,
            ((w0 as u128) << 43) | ((w1 as u128) & ((1u128 << 43) - 1))
        );
        assert!(value < (1u128 << 107));
        assert_eq!(reservoir.avail, 21);
        assert_eq!(entropy.next, 2);
        let consumed = entropy.supplied - u64::from(reservoir.avail);
        assert_eq!(consumed, 107);

        let mut entropy = ScriptedWords {
            words: [w0, w1],
            next: 0,
            supplied: 0,
        };
        let mut reservoir = BitReservoir::new();
        assert_eq!(
            uniform_below(&mut entropy, &mut reservoir, 1u128 << 64),
            u128::from(w0)
        );
        assert_eq!(reservoir.avail, 0);
        assert_eq!(entropy.next, 1);
        let consumed = entropy.supplied - u64::from(reservoir.avail);
        assert_eq!(consumed, 64);
    }

    #[test]
    fn uniform_below_split_is_exact() {
        let n: u128 = 20;
        let draws = 200_000;
        let mut e = SeededRng::new(11, 13);
        let mut r = BitReservoir::new();
        let mut e2 = SeededRng::new(11, 13);
        let mut r2 = BitReservoir::new();
        let mut counts = [0usize; 20];
        for _ in 0..draws {
            let base = uniform_below(&mut e, &mut r, n);
            let split = uniform_below_split(&mut e2, &mut r2, n);
            assert!(split < n);
            assert_eq!(base < n, true);
            counts[split as usize] += 1;
        }
        let exp = draws as f64 / 20.0;
        let chi2: f64 = counts
            .iter()
            .map(|&c| {
                let d = c as f64 - exp;
                d * d / exp
            })
            .sum();
        assert!(chi2 < 43.8, "chi2 {chi2} for 19 df");
    }

    #[test]
    fn uniform_below_split_powers_and_odd_fallback() {
        for n in [2u128, 8, 1024, 5, 7, 9] {
            let mut e = SeededRng::new(3, 4);
            let mut r = BitReservoir::new();
            let mut e2 = SeededRng::new(3, 4);
            let mut r2 = BitReservoir::new();
            for _ in 0..100 {
                assert_eq!(
                    uniform_below(&mut e, &mut r, n),
                    uniform_below_split(&mut e2, &mut r2, n)
                );
            }
        }
    }

    #[test]
    #[ignore]
    fn bench_uniform_below_paths() {
        use std::hint::black_box;
        use std::time::Instant;
        let n = 5u128 << 102;
        let draws = 2_000_000;
        let mut e = SeededRng::new(1, 2);
        let mut r = BitReservoir::new();
        let t = Instant::now();
        for _ in 0..draws {
            black_box(uniform_below(&mut e, &mut r, n));
        }
        println!("uniform_below       {:?}", t.elapsed());
        let mut e = SeededRng::new(1, 2);
        let mut r = BitReservoir::new();
        let t = Instant::now();
        for _ in 0..draws {
            black_box(uniform_below_split(&mut e, &mut r, n));
        }
        println!("uniform_below_split {:?}", t.elapsed());
    }
}
