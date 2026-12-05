use crate::bounded::bounded_u64;
use crate::dist::alloc_transition;
use crate::rng::Entropy;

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
fn bounded_u64_mulhi_equality_u32() {
    let x1: u64 = kani::any();
    let n: u64 = kani::any();
    if !(n >= 2 && n <= 1024) {
        return;
    }
    if x1 >= (1 << 32) || !accepted(x1, n) {
        return;
    }
    let mut e = TwoWords { xs: [x1, x1], i: 0 };
    let r = bounded_u64(&mut e, n);
    assert!(r == (((x1 as u128) * (n as u128)) >> 64) as u64);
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
