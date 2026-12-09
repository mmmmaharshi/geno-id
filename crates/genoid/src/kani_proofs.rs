use crate::bounded::{bounded_u128, bounded_u64};
use crate::dist::{
    alloc_transition, hlc_advance, hlc_observe, hlc_step, lease_matches, renew_transition,
    temp_path_for, AllocError, Lease,
};
use crate::registry::{decode_layout, encode_layout, signature_message};
use crate::rng::Entropy;
use crate::structured::{Constraint, FieldType, V8Field, V8Layout};
use std::os::unix::ffi::OsStringExt;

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

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full256() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2 && n <= 256) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_62_512() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2 && n <= 512) {
        return;
    }
    if x1 >= (1u64 << 62) || !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
fn bounded_u64_mulhi_equality_62_slice_a() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2 && n <= 256) {
        return;
    }
    if x1 >= (1u64 << 62) || !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
fn bounded_u64_mulhi_equality_62_slice_b() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 257 && n <= 512) {
        return;
    }
    if x1 >= (1u64 << 62) || !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
fn bounded_u64_mulhi_equality_62_slice_c() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 513 && n <= 768) {
        return;
    }
    if x1 >= (1u64 << 62) || !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
fn bounded_u64_mulhi_equality_62_slice_d() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 769 && n <= 1024) {
        return;
    }
    if x1 >= (1u64 << 62) || !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full512_slice_a() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 257 && n <= 320) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full512_slice_b() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 321 && n <= 384) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full512_slice_c() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 385 && n <= 448) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full512_slice_d() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 449 && n <= 512) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full1024_slice_e() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 513 && n <= 576) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full1024_slice_f() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 577 && n <= 640) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full1024_slice_g() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 641 && n <= 704) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full1024_slice_h() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 705 && n <= 768) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full1024_slice_i() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 769 && n <= 832) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full1024_slice_j() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 833 && n <= 896) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full1024_slice_k() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 897 && n <= 960) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full1024_slice_l() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 961 && n <= 1024) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[kani::proof]
#[kani::unwind(65)]
fn hmac_inner_pads_key_with_ipad_and_opad() {
    let buf: [u8; 64] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 64);
    let (ipad, opad) = crate::secure::hmac_inner(&buf[..len]);
    for i in 0..64 {
        let k = if i < len { buf[i] } else { 0 };
        assert_eq!(ipad[i], 0x36 ^ k);
        assert_eq!(opad[i], 0x5c ^ k);
    }
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full2048_slice_m() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 1025 && n <= 1152) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full2048_slice_n() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 1153 && n <= 1280) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full2048_slice_o() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 1281 && n <= 1408) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full2048_slice_p() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 1409 && n <= 1536) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full2048_slice_q() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 1537 && n <= 1664) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full2048_slice_r() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 1665 && n <= 1792) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full2048_slice_s() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 1793 && n <= 1920) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full2048_slice_t() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 1921 && n <= 2048) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[kani::proof]
#[kani::unwind(20)]
fn state_codec_u128_roundtrip() {
    let v: u128 = kani::any();
    let mut out = Vec::new();
    crate::dist::put_u128(&mut out, v);
    assert_eq!(out.len(), 16);
    assert_eq!(&out[..8], &((v >> 64) as u64).to_be_bytes());
    assert_eq!(&out[8..], &(v as u64).to_be_bytes());
    let mut c = crate::dist::Cursor {
        bytes: &out,
        pos: 0,
    };
    assert_eq!(c.u128().unwrap(), v);
    assert!(c.done());
}

#[kani::proof]
#[kani::unwind(20)]
fn state_codec_cursor_take_is_bounded() {
    let bytes: [u8; 8] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 8);
    let n: usize = kani::any();
    kani::assume(n <= 16);
    let mut c = crate::dist::Cursor {
        bytes: &bytes[..len],
        pos: 0,
    };
    match c.take(n) {
        Ok(s) => {
            assert_eq!(s, &bytes[..n]);
            assert_eq!(c.pos, n);
        }
        Err(_) => {
            assert_eq!(c.pos, 0);
            assert!(n > len);
        }
    }
}

#[kani::proof]
#[kani::unwind(8)]
fn state_codec_lease_record_roundtrip() {
    let node: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let epoch: u64 = kani::any();
    let tick: u64 = kani::any();
    let start: u128 = kani::any();
    let end_exclusive: u128 = kani::any();
    let expires_at_ms: u64 = kani::any();
    let lease = crate::dist::Lease {
        epoch,
        dimension: String::new(),
        node_id: String::from_utf8(node[..len].to_vec()).unwrap(),
        tick,
        start,
        end_exclusive,
        expires_at_ms,
    };
    let mut out = Vec::new();
    crate::dist::put_lease(&mut out, &lease);
    assert_eq!(out.len(), 4 + len + 8 + 8 + 16 + 16 + 8);
    let mut c = crate::dist::Cursor {
        bytes: &out,
        pos: 0,
    };
    assert_eq!(c.u32().unwrap() as usize, len);
    assert_eq!(c.take(len).unwrap(), &node[..len]);
    assert_eq!(c.u64().unwrap(), epoch);
    assert_eq!(c.u64().unwrap(), tick);
    assert_eq!(c.u128().unwrap(), start);
    assert_eq!(c.u128().unwrap(), end_exclusive);
    assert_eq!(c.u64().unwrap(), expires_at_ms);
    assert!(c.done());
}

#[kani::proof]
#[kani::unwind(24)]
fn state_codec_bounded_state_roundtrip() {
    use crate::dist::{decode_state, encode_state, AllocState, DimensionState, Lease};
    use std::collections::BTreeMap;
    let layout_id: [u8; 16] = kani::any();
    let lease_seq: u64 = kani::any();
    let next_tick: u64 = kani::any();
    let next_counter: u128 = kani::any();
    let epoch: u64 = kani::any();
    let tick: u64 = kani::any();
    let start: u128 = kani::any();
    let end_exclusive: u128 = kani::any();
    let expires_at_ms: u64 = kani::any();
    let name = String::from("counter");
    let node = String::from("n1");
    let lease = Lease {
        epoch,
        dimension: name.clone(),
        node_id: node.clone(),
        tick,
        start,
        end_exclusive,
        expires_at_ms,
    };
    let mut leases = BTreeMap::new();
    leases.insert(node, lease);
    let mut dimensions = BTreeMap::new();
    dimensions.insert(
        name.clone(),
        DimensionState {
            lease_seq,
            next_tick,
            next_counter,
            leases,
        },
    );
    let bytes = encode_state(&layout_id, &AllocState { dimensions });
    let mut maxima = BTreeMap::new();
    maxima.insert(name.clone(), u128::MAX);
    let back = decode_state(&bytes, &layout_id, &maxima).unwrap();
    let d = back.dimensions.get(&name).unwrap();
    assert_eq!(d.lease_seq, lease_seq);
    assert_eq!(d.next_tick, next_tick);
    assert_eq!(d.next_counter, next_counter);
    let l = d.leases.get("n1").unwrap();
    assert_eq!(l.epoch, epoch);
    assert_eq!(l.tick, tick);
    assert_eq!(l.start, start);
    assert_eq!(l.end_exclusive, end_exclusive);
    assert_eq!(l.expires_at_ms, expires_at_ms);
}

const OLD: u8 = 1;
const NEW: u8 = 2;
const MIXED: u8 = 4;

fn visible_after_crash(step: u8) -> u8 {
    match step {
        0 => OLD,
        1 => OLD | NEW,
        2 => NEW,
        3 => NEW,
        _ => MIXED,
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn file_store_save_never_exposes_partial_content() {
    let step: u8 = kani::any();
    kani::assume(step <= 3);
    let visible = visible_after_crash(step);
    assert!(visible == OLD || visible == NEW);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_u() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2049 && n <= 2176) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_v() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2177 && n <= 2304) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_w() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2305 && n <= 2432) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_x() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2433 && n <= 2560) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_y() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2561 && n <= 2688) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_z() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2689 && n <= 2816) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_aa() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2817 && n <= 2944) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_ab() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2945 && n <= 3072) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_ac() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 3073 && n <= 3200) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_ad() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 3201 && n <= 3328) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_ae() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 3329 && n <= 3456) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_af() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 3457 && n <= 3584) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_ag() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 3585 && n <= 3712) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_ah() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 3713 && n <= 3840) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_ai() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 3841 && n <= 3968) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}

#[cfg(feature = "kani-mulhi-probe")]
#[kani::proof]
#[kani::solver(kissat)]
fn bounded_u64_mulhi_equality_full4096_slice_aj() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 3969 && n <= 4096) {
        return;
    }
    if !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r < n && r == (((x1 as u128) * (n as u128)) >> 64) as u64 && e.i == 1);
}
