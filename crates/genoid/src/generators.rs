//! Base UUID generators: v4, v7, insecure Math.random, SHA-256 hash.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::rng::fill_random;
use crate::to_uuid_string;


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

pub fn gen_v7() -> String {
    let mut rnd = [0u8; 10];
    fill_random(&mut rnd);
    let ts = now_ms();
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

pub fn gen_math_random() -> String {
    // Insecure baseline, v4-format. Uses OS bytes here (port note: TS used Math.random/Xorshift128+).
    let mut b = [0u8; 16];
    fill_random(&mut b);
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    to_uuid_string(&b)
}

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
