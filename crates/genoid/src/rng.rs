//! Seeded RNG (exact TS createSeededRandom port) and OS entropy fill.

use core::mem::MaybeUninit;

pub(crate) fn fill_random(buf: &mut [u8]) {
    // SAFETY: u8 and MaybeUninit<u8> share layout; fill_uninit fully writes buf on success.
    let uninit = unsafe { &mut *(buf as *mut [u8] as *mut [MaybeUninit<u8>]) };
    if getrandom::fill_uninit(uninit).is_err() {
        getrandom::fill(buf).expect("GenoID: OS CSPRNG unavailable");
    }
}

/// Byte source for generation.
///
/// Production code uses OsRng. Tests and golden vectors use SeededRng.
/// The trait is deliberately small: every draw in the library is a bounded
/// draw over bytes from one source, so exactness can be checked once.
pub trait Entropy {
    /// Fill buf with entropy.
    fn fill(&mut self, buf: &mut [u8]);

    /// Next 32 bits, little-endian from Entropy::fill.
    fn next_u32(&mut self) -> u32 {
        let mut b = [0u8; 4];
        self.fill(&mut b);
        u32::from_le_bytes(b)
    }

    /// Next 64 bits, little-endian from Entropy::fill.
    fn next_u64(&mut self) -> u64 {
        let mut b = [0u8; 8];
        self.fill(&mut b);
        u64::from_le_bytes(b)
    }

    /// Next 128 bits, little-endian from Entropy::fill.
    fn next_u128(&mut self) -> u128 {
        let mut b = [0u8; 16];
        self.fill(&mut b);
        u128::from_le_bytes(b)
    }
}

/// OS CSPRNG entropy source.
pub struct OsRng;

impl Entropy for OsRng {
    fn fill(&mut self, buf: &mut [u8]) {
        fill_random(buf);
    }
}

// Seeded RNG porting createSeededRandom (TS) exactly: u32 wrapping arithmetic.
/// Deterministic RNG matching TS createSeededRandom bit-for-bit; test and golden-vector use only.
pub struct SeededRng {
    s: u32,
}

impl SeededRng {
    /// Combine two seed words as imul(seed0, 0x9E3779B9) + seed1 (wrapping u32).
    pub fn new(seed0: u32, seed1: u32) -> Self {
        let s = seed0.wrapping_mul(0x9E3779B9).wrapping_add(seed1);
        Self { s }
    }
    fn next_u32_inner(&mut self) -> u32 {
        self.s = self.s.wrapping_add(0x9E3779B9);
        let mut z = (self.s ^ (self.s >> 15)).wrapping_mul(0x85EBCB6B);
        z = (z ^ (z >> 13)).wrapping_mul(0xC2B2AE35);
        z ^= z >> 16;
        z
    }
    /// Fill a buffer with deterministic bytes, four per draw in little-endian order.
    pub fn fill(&mut self, buf: &mut [u8]) {
        let mut off = 0;
        while off < buf.len() {
            let u = self.next_u32_inner();
            for k in 0..4 {
                if off < buf.len() {
                    buf[off] = ((u >> (8 * k)) & 0xFF) as u8;
                    off += 1;
                }
            }
        }
    }
}

impl Entropy for SeededRng {
    fn fill(&mut self, buf: &mut [u8]) {
        SeededRng::fill(self, buf);
    }
}
