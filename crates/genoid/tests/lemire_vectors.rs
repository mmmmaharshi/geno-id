//! Differential vectors linking the Rust bounded draw to the Lean model
//! in lean/Genoid/Bounded.lean.
//!
//! The Lean goldens cover n = 1, 5, and 2^64. Rust's u64 bound cannot express
//! 2^64, so the shared u64 vectors use n = 1 and 5; the interval check runs
//! over a dense sample of every n in 2..=32.

use genoid::{bounded_u64, Entropy};

struct SeqEntropy {
    xs: Vec<u64>,
    i: usize,
}

impl SeqEntropy {
    fn new(xs: Vec<u64>) -> Self {
        Self { xs, i: 0 }
    }
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let v = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
    fn next_u64(&mut self) -> u64 {
        let v = self.xs[self.i.min(self.xs.len() - 1)];
        self.i += 1;
        v
    }
}

const B: u128 = 1u128 << 64;

fn high(x: u64, n: u64) -> u64 {
    (((x as u128) * (n as u128)) / B) as u64
}

fn low(x: u64, n: u64) -> u64 {
    (((x as u128) * (n as u128)) % B) as u64
}

fn ceil_div(a: u128, n: u64) -> u64 {
    a.div_ceil(n as u128) as u64
}

fn start(y: u64, n: u64) -> u64 {
    let threshold = n.wrapping_neg() % n;
    ceil_div((y as u128) * B + threshold as u128, n)
}

#[test]
fn rust_matches_lean_golden_vectors() {
    // lean/Genoid/Bounded.lean: lemire_golden_n1_x0, n1_x1, n5_x1, n5_x2.
    let cases: &[(u64, &[u64], u64)] = &[
        (1, &[0], 0),
        (1, &[1], 0),
        (5, &[1], 0),
        (5, &[2], 0),
        // n5_x0 is a rejected draw; the next accepted word is x=1.
        (5, &[0, 1], 0),
    ];
    for &(n, xs, expected) in cases {
        let mut e = SeqEntropy::new(xs.to_vec());
        assert_eq!(bounded_u64(&mut e, n), expected, "n={n} xs={xs:?}");
    }
}

#[test]
fn interval_lemma_holds_on_a_dense_sample() {
    // For every n in 2..=32 and every x in 0..4096: an accepted x lies in
    // [start(high), start(high)+q), exactly the Lean bijection's interval.
    for n in 2u64..=32 {
        let q = (B / n as u128) as u64;
        let threshold = n.wrapping_neg() % n;
        for x in 0u64..4096 {
            if low(x, n) < threshold {
                continue;
            }
            let y = high(x, n);
            let s = start(y, n);
            assert!(s <= x, "n={n} x={x} y={y} start={s}");
            assert!(x < s + q, "n={n} x={x} y={y} start={s} q={q}");
            let mut e = SeqEntropy::new(vec![x]);
            assert_eq!(bounded_u64(&mut e, n), y, "n={n} x={x}");
        }
    }
}

#[test]
fn mulhi_equality_holds_on_the_unproven_corner_boundaries() {
    // Deterministic (not Kani) coverage of the corner the solver could not
    // close: full-width inputs with n > 320, and large n. For every accepted
    // first word the shipped draw must equal Lemire multiply-high and
    // consume exactly one word.
    let xs: [u64; 10] = [
        0,
        1,
        2,
        (1 << 48) - 1,
        1 << 48,
        (1 << 62) - 1,
        1 << 62,
        u64::MAX - 1,
        u64::MAX,
        0xDEAD_BEEF_CAFE_BABE,
    ];
    for n in [321u64, 512, 1024, 4096, 1 << 20, u64::MAX] {
        let threshold = n.wrapping_neg() % n;
        for x in xs {
            if low(x, n) < threshold {
                continue;
            }
            let mut e = SeqEntropy::new(vec![x]);
            let r = bounded_u64(&mut e, n);
            assert_eq!(r, high(x, n), "n={n} x={x}");
            assert!(r < n, "n={n} x={x} r={r}");
            assert_eq!(e.i, 1, "n={n} x={x}: accepted word must be the only draw");
        }
    }
    // A rejected first word on the corner is skipped, never accepted.
    let mut e = SeqEntropy::new(vec![0, u64::MAX]);
    assert_eq!(bounded_u64(&mut e, 321), high(u64::MAX, 321));
    assert_eq!(e.i, 2, "rejected corner word must consume one draw");
}

#[test]
fn rejected_word_is_skipped() {
    // n=5, x=0 has low=0 < 2^64%5=1, so it is rejected; x=1 accepts.
    let mut e = SeqEntropy::new(vec![0, 1]);
    assert_eq!(bounded_u64(&mut e, 5), 0);
    assert_eq!(e.i, 2, "the rejected word must consume one draw");
}
