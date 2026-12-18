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

    /// Fill several buffers in order. Sources that pay a syscall per call
    /// override this to make one request; the default keeps the per-buffer
    /// sequence, so seeded streams are unchanged.
    fn fill_parts(&mut self, parts: &mut [&mut [u8]]) {
        for part in parts.iter_mut() {
            self.fill(part);
        }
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

    /// One CSPRNG request for every buffer a caller needs at once.
    fn fill_parts(&mut self, parts: &mut [&mut [u8]]) {
        let total: usize = parts.iter().map(|p| p.len()).sum();
        if total <= 40 {
            let mut tmp = [0u8; 40];
            fill_random(&mut tmp[..total]);
            let mut off = 0;
            for part in parts.iter_mut() {
                let n = part.len();
                part.copy_from_slice(&tmp[off..off + n]);
                off += n;
            }
        } else {
            let mut tmp = vec![0u8; total];
            fill_random(&mut tmp);
            let mut off = 0;
            for part in parts.iter_mut() {
                let n = part.len();
                part.copy_from_slice(&tmp[off..off + n]);
                off += n;
            }
        }
    }
}

/// Entropy adapter that serves draws from a fixed-size buffer and refills it
/// with one request to the inner source. Use only where the inner source is a
/// true entropy device: buffering changes the byte-consumption order.
pub(crate) struct BufferedEntropy<E: Entropy> {
    inner: E,
    buf: [u8; ENTROPY_BUF],
    pos: usize,
    len: usize,
}

/// Native calls keep a fresh buffer per ID (fork-safe); wasm instances have
/// no fork and pay a JS crypto round-trip per request, so they keep it.
const ENTROPY_BUF: usize = if cfg!(target_arch = "wasm32") {
    256
} else {
    64
};

impl<E: Entropy> BufferedEntropy<E> {
    #[cfg(test)]
    pub(crate) fn inner(&self) -> &E {
        &self.inner
    }

    pub(crate) fn new(inner: E) -> Self {
        Self {
            inner,
            buf: [0; ENTROPY_BUF],
            pos: 0,
            len: 0,
        }
    }
}

impl<E: Entropy> Entropy for BufferedEntropy<E> {
    fn fill(&mut self, out: &mut [u8]) {
        let mut off = 0;
        while off < out.len() {
            if self.pos == self.len {
                self.inner.fill(&mut self.buf);
                self.pos = 0;
                self.len = self.buf.len();
            }
            let n = (self.len - self.pos).min(out.len() - off);
            out[off..off + n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
            self.pos += n;
            off += n;
        }
    }
}

/// Deterministic seeded source: u32 wrapping arithmetic, mirrored by the Lean model
/// and used by tests, benches, and golden-vector runs.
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
