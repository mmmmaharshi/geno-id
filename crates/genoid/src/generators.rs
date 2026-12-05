//! Base UUID generators: v4, v7, insecure Math.random, SHA-256 hash.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::rng::fill_random;
use crate::to_uuid_string;

/// Random v4 UUID from the OS CSPRNG (version nibble 4, RFC 4122 variant).
pub fn gen_v4_native() -> String {
    let mut b = [0u8; 16];
    fill_random(&mut b);
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    to_uuid_string(&b)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Time-ordered v7 UUID: 48-bit millisecond timestamp plus 74 random bits.
pub fn gen_v7() -> String {
    gen_v7_at(now_ms())
}

/// Time-ordered v7 UUID with caller-supplied millisecond timestamp (hosts without a clock pass their own time).
pub fn gen_v7_at(ts: u64) -> String {
    let mut rnd = [0u8; 10];
    fill_random(&mut rnd);
    let mut b = [0u8; 16];
    b[0] = ((ts >> 40) & 0xFF) as u8;
    b[1] = ((ts >> 32) & 0xFF) as u8;
    b[2] = ((ts >> 24) & 0xFF) as u8;
    b[3] = ((ts >> 16) & 0xFF) as u8;
    b[4] = ((ts >> 8) & 0xFF) as u8;
    b[5] = (ts & 0xFF) as u8;
    b[6..16].copy_from_slice(&rnd);
    b[6] = (b[6] % 16) + 0x70;
    b[8] = (b[8] % 64) + 0x80;
    to_uuid_string(&b)
}

thread_local! {
    static XS: std::cell::Cell<(u32, u32, u32, u32)> = std::cell::Cell::new(seed_xs());
}

fn seed_xs() -> (u32, u32, u32, u32) {
    let mut b = [0u8; 16];
    fill_random(&mut b);
    (
        u32::from_le_bytes(b[0..4].try_into().unwrap()),
        u32::from_le_bytes(b[4..8].try_into().unwrap()),
        u32::from_le_bytes(b[8..12].try_into().unwrap()),
        u32::from_le_bytes(b[12..16].try_into().unwrap()),
    )
}

fn xs_next() -> u32 {
    XS.with(|c| {
        let (mut x, mut y, mut z, mut w) = c.get();
        let t = x ^ (x << 11);
        x = y;
        y = z;
        z = w;
        w = w ^ (w >> 19) ^ t ^ (t >> 8);
        c.set((x, y, z, w));
        w
    })
}

/// Insecure v4-shaped baseline: Xorshift128+ seeded from the OS once per thread.
///
/// This is the `Math.random` class of generator, not a CSPRNG. It exists so the
/// benchmark's "insecure" arm is actually insecure.
pub fn gen_math_random() -> String {
    let mut b = [0u8; 16];
    for chunk in b.chunks_mut(4) {
        chunk.copy_from_slice(&xs_next().to_le_bytes());
    }
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    to_uuid_string(&b)
}

/// Hash-derived UUID: SHA-256 over 32 random bytes, first 16 bytes with version nibble 5.
pub fn gen_hash_uuid() -> String {
    use sha2::{Digest, Sha256};
    let mut seed = [0u8; 32];
    fill_random(&mut seed);
    let digest = Sha256::digest(seed);
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] % 16) + 0x50;
    b[8] = (b[8] % 64) + 0x80;
    to_uuid_string(&b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uuid_to_bytes;

    #[test]
    fn v7_at_uses_given_timestamp() {
        let ts = 1_700_000_000_000u64;
        let a = gen_v7_at(ts);
        let b = gen_v7_at(ts);
        let ba = uuid_to_bytes(&a).unwrap();
        let bb = uuid_to_bytes(&b).unwrap();
        // same 48-bit timestamp prefix on both calls
        assert_eq!(ba[0..6], bb[0..6]);
        let mut t = 0u64;
        for &x in &ba[0..6] {
            t = (t << 8) | x as u64;
        }
        assert_eq!(t, ts & 0xFFFFFFFFFFFF);
        // random suffix differs, version nibble is 7
        assert_eq!(ba[6] >> 4, 0x7);
        assert_ne!(a, b);
    }
}
