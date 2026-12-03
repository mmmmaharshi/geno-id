//! Pooled GenoID generation: GA crossover/mutation over a CSPRNG pool.

use std::cell::RefCell;
use std::sync::{Mutex, OnceLock};

use crate::rng::{fill_random, SeededRng};
use crate::to_uuid_string;

#[inline]
/// GA mutation stir: a byte XOR its rotate-left-3.
pub fn scramble_byte(b: u8) -> u8 {
    let rot = ((b as u16) << 3 | (b as u16) >> 5) as u8;
    b ^ rot
}

/// XOR one child byte with the mix byte, optionally scrambled first; index wraps modulo 16.
pub fn mutate_child(child: &mut [u8; 16], mut_pos: usize, mix_byte: u8, use_scramble: bool) {
    let mix = if use_scramble {
        scramble_byte(mix_byte)
    } else {
        mix_byte
    };
    child[mut_pos % 16] ^= mix;
}
/// Raw bytes consumed per pool entry: two 16-byte parents plus cut and mutate selectors.
pub const GENO_ENTRY_BYTES: usize = 34;
/// Default pool size: 256 IDs per OS entropy refill.
pub const GENO_POOL_DEFAULT: usize = 256;

/// Pooled GenoID generator: refills N entries per OS entropy draw and composes each by crossover plus mutation.
pub struct GenoPool {
    buf: Vec<u8>,
    idx: usize,
    n: usize,
}

impl GenoPool {
    /// Create a pool emitting `n` IDs per refill; refills immediately so the first call never blocks.
    pub fn new(n: usize) -> Self {
        let mut p = Self {
            buf: vec![0u8; GENO_ENTRY_BYTES * n],
            idx: n,
            n,
        };
        p.refill_random();
        p
    }
    fn refill_random(&mut self) {
        fill_random(&mut self.buf);
        self.compose_entries();
        self.idx = 0;
    }
    fn compose_entries(&mut self) {
        let mut child = [0u8; 16];
        for i in 0..self.n {
            let off = i * GENO_ENTRY_BYTES;
            let cut = (self.buf[off + 32] % 16) as usize;
            let mut_pos = (self.buf[off + 33] % 16) as usize;
            child[..cut].copy_from_slice(&self.buf[off..off + cut]);
            child[cut..].copy_from_slice(&self.buf[off + 16 + cut..off + 32]);
            let mix = self.buf[off + ((mut_pos + 1) % 16)];
            mutate_child(&mut child, mut_pos, mix, true);
            child[6] = (child[6] % 16) + 0x80;
            child[8] = (child[8] % 64) + 0x80;
            self.buf[off..off + 16].copy_from_slice(&child);
        }
    }
    /// Next ID, refilling the pool from the OS CSPRNG when exhausted.
    pub fn next_id(&mut self) -> String {
        if self.idx >= self.n {
            self.refill_random();
        }
        let off = self.idx * GENO_ENTRY_BYTES;
        self.idx += 1;
        to_uuid_string(&self.buf[off..off + 16])
    }
    // deterministic refill for tests / golden vectors
    /// Refill from a seeded RNG instead of the OS: deterministic tests and golden vectors.
    pub fn refill_seeded(&mut self, rng: &mut SeededRng) {
        rng.fill(&mut self.buf);
        self.compose_entries();
        self.idx = 0;
    }
}

fn global_pool() -> &'static Mutex<GenoPool> {
    static POOL: OnceLock<Mutex<GenoPool>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(GenoPool::new(GENO_POOL_DEFAULT)))
}

thread_local! {
    static LOCAL_POOL: RefCell<GenoPool> = RefCell::new(GenoPool::new(GENO_POOL_DEFAULT));
}

/// Global singleton matching TS genGenoID(): pooled CSPRNG, refills every N IDs.
/// Thread-local pooled GenoID (v8, version nibble 8) with the process-wide pool as fallback.
pub fn gen_genoid() -> String {
    LOCAL_POOL
        .try_with(|pool| pool.borrow_mut().next_id())
        .unwrap_or_else(|_| global_pool().lock().unwrap().next_id())
}
#[cfg(test)]
mod pool_tests {
    use super::*;
    use crate::uuid_to_bytes;
    #[test]
    fn global_genoid_nibbles() {
        for _ in 0..50 {
            let b = uuid_to_bytes(&gen_genoid()).unwrap();
            assert_eq!(b[6] >> 4, 0x8);
            assert_eq!(b[8] >> 6, 0b10);
        }
    }
    #[test]
    fn concurrent_genoid_nibbles_unique() {
        use std::collections::HashSet;
        let handles: Vec<_> = (0..8)
            .map(|_| std::thread::spawn(|| (0..200).map(|_| gen_genoid()).collect::<Vec<_>>()))
            .collect();
        let mut seen = HashSet::new();
        for h in handles {
            for id in h.join().unwrap() {
                let b = uuid_to_bytes(&id).unwrap();
                assert_eq!(b[6] >> 4, 0x8);
                assert_eq!(b[8] >> 6, 0b10);
                assert!(seen.insert(id));
            }
        }
    }
}
