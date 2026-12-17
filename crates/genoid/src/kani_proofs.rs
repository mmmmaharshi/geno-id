use crate::bitstream::{uniform_below, BitReservoir};
use crate::bounded::{bounded_u128, bounded_u64};
use crate::dist::{
    alloc_transition, hlc_advance, hlc_observe, hlc_step, lease_matches, renew_transition,
    temp_path_for, AllocError, Lease,
};
use crate::registry::{decode_layout, encode_layout, signature_message};
use crate::rng::Entropy;
use crate::structured::{Constraint, FieldType, V8Field, V8Layout};

struct TwoWords {
    xs: [u64; 2],
    i: usize,
}

impl Entropy for TwoWords {
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let v = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
    fn next_u64(&mut self) -> u64 {
        let v = self.xs[self.i.min(1)];
        self.i += 1;
        v
    }
}

fn accepted(x: u64, n: u64) -> bool {
    let low = ((x as u128) * (n as u128)) as u64;
    low >= n || low >= n.wrapping_neg() % n
}

#[kani::proof]
fn bounded_u64_accepted_first() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2 && n <= 1024) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && e.i == 1);
}

#[kani::proof]
fn bounded_u64_reject_then_accept() {
    let x1: u64 = kani::any();
    let x2: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2 && n <= 1024) {
        return;
    }
    if accepted(x1, n) || !accepted(x2, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x2], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && e.i == 2);
}

#[kani::proof]
fn alloc_transition_pointer_monotone() {
    let counter_max: u64 = kani::any();
    if !(counter_max >= 1 && counter_max <= (1 << 20)) {
        return;
    }
    let next_tick: u64 = kani::any();
    let req_tick: u64 = kani::any();
    if !(next_tick < (1 << 40) && req_tick < (1 << 40)) {
        return;
    }
    let next_counter: u64 = kani::any();
    if next_counter >= (1 << 20) {
        return;
    }
    let block_size: u64 = kani::any();
    if !(block_size >= 1 && block_size <= (1 << 20)) {
        return;
    }
    let ((tick, start, end), (nt, nc)) = alloc_transition(
        counter_max as u128,
        next_tick,
        next_counter as u128,
        req_tick,
        block_size,
    )
    .expect("transition");
    let max_plus = counter_max as u128 + 1;
    assert!(end <= max_plus);
    assert!(start <= end);
    assert!(tick >= req_tick && tick >= next_tick);
    assert!(nt > next_tick || (nt == next_tick && (next_counter as u128) <= nc));
    if req_tick <= next_tick && (next_counter as u128) < max_plus {
        assert!(start == next_counter as u128);
    }
}

struct TwoWords128 {
    xs: [u128; 2],
    i: usize,
}

impl Entropy for TwoWords128 {
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(16) {
            let v = self.next_u128().to_be_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
    fn next_u128(&mut self) -> u128 {
        let v = self.xs[self.i.min(1)];
        self.i += 1;
        v
    }
}

#[kani::proof]
fn bounded_u128_accepted_first() {
    let x1: u128 = kani::any();
    let n: u128 = (1u128 << 64) + 12345;
    let mask: u128 = (1u128 << 65) - 1;
    if (x1 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x1], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x1 & mask) && e.i == 1);
}

#[kani::proof]
fn bounded_u128_reject_then_accept() {
    let x1: u128 = kani::any();
    let x2: u128 = kani::any();
    let n: u128 = (1u128 << 100) + 7;
    let mask: u128 = (1u128 << 101) - 1;
    if (x1 & mask) < n || (x2 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x2], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x2 & mask) && e.i == 2);
}

fn any_lease() -> Lease {
    Lease {
        epoch: kani::any(),
        dimension: "d".to_string(),
        node_id: "n".to_string(),
        tick: kani::any(),
        start: kani::any(),
        end_exclusive: kani::any(),
        expires_at_ms: kani::any(),
    }
}

#[kani::proof]
fn lease_matches_characterization() {
    let cur = any_lease();
    let pres = any_lease();
    let expected = cur.epoch == pres.epoch
        && cur.tick == pres.tick
        && cur.start == pres.start
        && cur.end_exclusive == pres.end_exclusive;
    assert!(lease_matches(&cur, &pres) == expected);
}

#[kani::proof]
fn renew_transition_branches() {
    let expires: u64 = kani::any();
    let now: u64 = kani::any();
    let ttl: u64 = kani::any();
    if ttl == 0 {
        return;
    }
    match renew_transition(expires, now, ttl) {
        Ok(v) => assert!(expires > now && v == now + ttl),
        Err(AllocError::Expired) => assert!(expires <= now),
        Err(AllocError::Invalid(_)) => assert!(now.checked_add(ttl).is_none()),
        Err(_) => assert!(false),
    }
}

#[kani::proof]
#[kani::unwind(48)]
fn signature_message_framing() {
    let id: [u8; 16] = kani::any();
    let enc: [u8; 8] = kani::any();
    let m = signature_message(&id, &enc);
    assert!(m.len() == 43);
    assert!(&m[0..19] == b"genoid-registry-v1\0");
    assert!(&m[19..35] == &id);
    assert!(&m[35..43] == &enc);
}

#[kani::proof]
fn hlc_step_strictly_increases() {
    let phys: u64 = kani::any();
    let log: u32 = kani::any();
    let at: u64 = kani::any();
    if phys == u64::MAX {
        return;
    }
    let next = hlc_step(phys, log, at);
    assert!(next > (phys, log));
    assert!(next.0 >= phys);
}

#[kani::proof]
fn hlc_observe_dominates_both() {
    let lp: u64 = kani::any();
    let ll: u32 = kani::any();
    let rp: u64 = kani::any();
    let rl: u32 = kani::any();
    let now: u64 = kani::any();
    let next = hlc_observe(lp, ll, rp, rl, now);
    assert!(next >= (rp, rl));
    if !(lp == u64::MAX && ll == u32::MAX) {
        assert!(next >= (lp, ll));
    }
}

#[kani::proof]
fn hlc_advance_characterization() {
    let phys: u64 = kani::any();
    let log: u32 = kani::any();
    let to: u64 = kani::any();
    let next = hlc_advance(phys, log, to);
    assert!(next == if to > phys { (to, 0) } else { (phys, log) });
    assert!(next >= (phys, log));
}

#[kani::proof]
fn bounded_u128_symbolic_accepted_first() {
    let x1: u128 = kani::any();
    let n: u128 = kani::any();
    if !(n > (1u128 << 64) && n <= (1u128 << 65)) {
        return;
    }
    let mask: u128 = (1u128 << 65) - 1;
    if (x1 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x1], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x1 & mask) && e.i == 1);
}

#[kani::proof]
fn bounded_u128_symbolic_reject_then_accept() {
    let x1: u128 = kani::any();
    let x2: u128 = kani::any();
    let n: u128 = kani::any();
    if !(n > (1u128 << 64) && n <= (1u128 << 65)) {
        return;
    }
    let mask: u128 = (1u128 << 65) - 1;
    if (x1 & mask) < n || (x2 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x2], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x2 & mask) && e.i == 2);
}

#[kani::proof]
fn bounded_u64_mulhi_equality_48() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2 && n <= 1024) {
        return;
    }
    if x1 >= (1u64 << 48) || !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[kani::proof]
fn bounded_u128_symbolic80_accepted_first() {
    let x1: u128 = kani::any();
    let n: u128 = kani::any();
    if !(n > (1u128 << 65) && n <= (1u128 << 80)) {
        return;
    }
    let bits = 128 - (n - 1).leading_zeros();
    let mask: u128 = (1u128 << bits) - 1;
    if (x1 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x1], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x1 & mask) && e.i == 1);
}

#[kani::proof]
fn bounded_u128_symbolic80_reject_then_accept() {
    let x1: u128 = kani::any();
    let x2: u128 = kani::any();
    let n: u128 = kani::any();
    if !(n > (1u128 << 65) && n <= (1u128 << 80)) {
        return;
    }
    let bits = 128 - (n - 1).leading_zeros();
    let mask: u128 = (1u128 << bits) - 1;
    if (x1 & mask) < n || (x2 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x2], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x2 & mask) && e.i == 2);
}

#[kani::proof]
fn bounded_u128_symbolic100_accepted_first() {
    let x1: u128 = kani::any();
    let n: u128 = kani::any();
    if !(n > (1u128 << 80) && n <= (1u128 << 100)) {
        return;
    }
    let bits = 128 - (n - 1).leading_zeros();
    let mask: u128 = (1u128 << bits) - 1;
    if (x1 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x1], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x1 & mask) && e.i == 1);
}

#[kani::proof]
fn bounded_u128_symbolic100_reject_then_accept() {
    let x1: u128 = kani::any();
    let x2: u128 = kani::any();
    let n: u128 = kani::any();
    if !(n > (1u128 << 80) && n <= (1u128 << 100)) {
        return;
    }
    let bits = 128 - (n - 1).leading_zeros();
    let mask: u128 = (1u128 << bits) - 1;
    if (x1 & mask) < n || (x2 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x2], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x2 & mask) && e.i == 2);
}

#[kani::proof]
fn bounded_u128_symbolic128_accepted_first() {
    let x1: u128 = kani::any();
    let n: u128 = kani::any();
    if !(n > (1u128 << 100)) {
        return;
    }
    let bits = 128 - (n - 1).leading_zeros();
    let mask: u128 = if bits == 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    };
    if (x1 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x1], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x1 & mask) && e.i == 1);
}

#[kani::proof]
fn bounded_u128_symbolic128_reject_then_accept() {
    let x1: u128 = kani::any();
    let x2: u128 = kani::any();
    let n: u128 = kani::any();
    if !(n > (1u128 << 100)) {
        return;
    }
    let bits = 128 - (n - 1).leading_zeros();
    let mask: u128 = if bits == 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    };
    if (x1 & mask) < n || (x2 & mask) >= n {
        return;
    }
    let mut e = TwoWords128 { xs: [x1, x2], i: 0 };
    let r = bounded_u128(&mut e, n);
    assert!(r == (x2 & mask) && e.i == 2);
}

/// One Kani harness per (n-range, optional x bound) slice of the multiplication-high
/// probe. Kani needs concrete ranges, so the space is covered by contiguous slices;
/// every slice keeps its name because the proof evidence pins them.
macro_rules! mulhi_probe {
    ($name:ident, $lo:expr, $hi:expr $(, xmax = $xmax:expr)? $(, solver = $solver:ident)?) => {
        #[cfg(feature = "kani-mulhi-probe")]
        #[kani::proof]
        $(#[kani::solver($solver)])?
        fn $name() {
            let x1: u64 = kani::any();
            let n: u64 = kani::any();
            if !(n >= $lo && n <= $hi) {
                return;
            }
            $(
                if x1 >= $xmax {
                    return;
                }
            )?
            if !accepted(x1, n) {
                return;
            }
            let mut e = TwoWords {
                xs: [x1, x1],
                i: 0,
            };
            let r = bounded_u64(&mut e, n);
            assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
        }
    };
}

mulhi_probe!(bounded_u64_mulhi_equality_full256, 2, 256, solver = kissat);
mulhi_probe!(
    bounded_u64_mulhi_equality_62_512,
    2,
    512,
    xmax = 1u64 << 62,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_62_slice_a,
    2,
    256,
    xmax = 1u64 << 62
);
mulhi_probe!(
    bounded_u64_mulhi_equality_62_slice_b,
    257,
    512,
    xmax = 1u64 << 62
);
mulhi_probe!(
    bounded_u64_mulhi_equality_62_slice_c,
    513,
    768,
    xmax = 1u64 << 62
);
mulhi_probe!(
    bounded_u64_mulhi_equality_62_slice_d,
    769,
    1024,
    xmax = 1u64 << 62
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full512_slice_a,
    257,
    320,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full512_slice_b,
    321,
    384,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full512_slice_c,
    385,
    448,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full512_slice_d,
    449,
    512,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full1024_slice_e,
    513,
    576,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full1024_slice_f,
    577,
    640,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full1024_slice_g,
    641,
    704,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full1024_slice_h,
    705,
    768,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full1024_slice_i,
    769,
    832,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full1024_slice_j,
    833,
    896,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full1024_slice_k,
    897,
    960,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full1024_slice_l,
    961,
    1024,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full2048_slice_m,
    1025,
    1152,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full2048_slice_n,
    1153,
    1280,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full2048_slice_o,
    1281,
    1408,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full2048_slice_p,
    1409,
    1536,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full2048_slice_q,
    1537,
    1664,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full2048_slice_r,
    1665,
    1792,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full2048_slice_s,
    1793,
    1920,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full2048_slice_t,
    1921,
    2048,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_u,
    2049,
    2176,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_v,
    2177,
    2304,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_w,
    2305,
    2432,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_x,
    2433,
    2560,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_y,
    2561,
    2688,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_z,
    2689,
    2816,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_aa,
    2817,
    2944,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_ab,
    2945,
    3072,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_ac,
    3073,
    3200,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_ad,
    3201,
    3328,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_ae,
    3329,
    3456,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_af,
    3457,
    3584,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_ag,
    3585,
    3712,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_ah,
    3713,
    3840,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_ai,
    3841,
    3968,
    solver = kissat
);
mulhi_probe!(
    bounded_u64_mulhi_equality_full4096_slice_aj,
    3969,
    4096,
    solver = kissat
);

struct WordReader {
    word: u64,
    fills: u32,
}

impl Entropy for WordReader {
    fn fill(&mut self, buf: &mut [u8]) {
        assert!(buf.len() == 8);
        buf.copy_from_slice(&self.word.to_le_bytes());
        self.fills += 1;
    }
}

struct TwoBitReader {
    bits: u8,
    fills: u32,
}

impl Entropy for TwoBitReader {
    fn fill(&mut self, buf: &mut [u8]) {
        let mut bytes = [0u8; 8];
        if self.fills == 0 {
            bytes[0] = self.bits & 0x03;
        }
        assert!(buf.len() == 8);
        buf.copy_from_slice(&bytes);
        self.fills += 1;
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn bit_reservoir_take_bits_small_k() {
    let k: u32 = kani::any();
    if !(k <= 8) {
        return;
    }
    let word: u64 = kani::any();
    let mut e = WordReader { word, fills: 0 };
    let mut r = BitReservoir::new();
    let v = r.take_bits(&mut e, k);
    let mask: u128 = if k == 0 { 0 } else { (1u128 << k) - 1 };
    assert!(v == (word as u128) & mask);
    assert!(v < (1u128 << k));
    assert!(e.fills == if k == 0 { 0 } else { 1 });
}

#[kani::proof]
#[kani::unwind(4)]
fn uniform_below_power_of_two_symbolic_word() {
    let k: u32 = kani::any();
    if !(k >= 1 && k <= 8) {
        return;
    }
    let word: u64 = kani::any();
    let n: u128 = 1u128 << k;
    let mut e = WordReader { word, fills: 0 };
    let mut r = BitReservoir::new();
    let v = uniform_below(&mut e, &mut r, n);
    assert!(v < n);
    assert!(v == (word as u128) & (n - 1));
    assert!(e.fills == 1);
}

#[kani::proof]
#[kani::unwind(8)]
fn uniform_below_symbolic_small_bound() {
    let n: u128 = kani::any();
    if !(n >= 2 && n <= 4) {
        return;
    }
    let bits: u8 = kani::any();
    if bits >= 4 {
        return;
    }
    let mut e = TwoBitReader { bits, fills: 0 };
    let mut r = BitReservoir::new();
    let v = uniform_below(&mut e, &mut r, n);
    assert!(v < n);
    assert!(e.fills == 1);
}

#[kani::proof]
#[kani::unwind(8)]
fn bit_reservoir_carries_and_refills_across_draws() {
    let w0: u64 = kani::any();
    let w1: u64 = kani::any();
    let k1: u32 = kani::any();
    let k2: u32 = kani::any();
    if !(k1 >= 1 && k1 <= 40 && k2 >= 1 && k2 <= 40) {
        return;
    }
    let mut e = TwoWords { xs: [w0, w1], i: 0 };
    let mut r = BitReservoir::new();
    let first = r.take_bits(&mut e, k1);
    let second = r.take_bits(&mut e, k2);
    let m1 = (1u128 << k1) - 1;
    let m2 = (1u128 << k2) - 1;
    assert!(first == (w0 as u128) & m1);
    let expected = if k1 + k2 <= 64 {
        ((w0 >> k1) as u128) & m2
    } else {
        let carry_bits = 64 - k1;
        let next_bits = k2 - carry_bits;
        let high = (w0 >> k1) & ((1u64 << carry_bits) - 1);
        let low = w1 & ((1u64 << next_bits) - 1);
        ((high as u128) << next_bits) | (low as u128)
    };
    assert!(second == expected);
}
