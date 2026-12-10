//! Comparison baselines: pg_uuid_v8 and ULID-v8.

use crate::to_uuid_string;

fn random_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("OS RNG unavailable");
    b
}

fn force_v8(b: &mut [u8]) {
    b[6] = (b[6] % 16) + 0x80;
    b[8] = (b[8] % 64) + 0x80;
}

const PG_KEY: [u8; 6] = [0x9e, 0x37, 0x79, 0xb9, 0x7f, 0x4a];

fn xor_timestamp(value: u64) -> u64 {
    let mut result = 0u64;
    for (i, &k) in PG_KEY.iter().enumerate() {
        let shift = 8 * (5 - i);
        let byte = ((value >> shift) & 0xFF) as u8;
        result = (result << 8) | (byte ^ k) as u64;
    }
    result & 0xFFFFFFFFFFFF
}

fn now_us() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// pg_uuid_v8-compatible timestamp-hiding v8 UUID: XOR-masked 48-bit microsecond timestamp, version nibble 4.
pub fn gen_pg_uuid_v8(now_us_opt: Option<u64>) -> String {
    let now = now_us_opt.unwrap_or_else(now_us);
    let ts = now & 0xFFFFFFFFFFFF;
    let enc = xor_timestamp(ts);
    let mut b = random_bytes(16);
    for (i, slot) in b.iter_mut().take(6).enumerate() {
        *slot = ((enc >> (8 * (5 - i))) & 0xFF) as u8;
    }
    b[6] = (b[6] % 16) + 0x40;
    b[8] = (b[8] % 64) + 0x80;
    to_uuid_string(&b)
}

/// ULID timestamp bits mapped into a v8 UUID for apples-to-apples comparison.
pub fn gen_ulid_v8(now_ms_opt: Option<u64>) -> String {
    let now = now_ms_opt.unwrap_or_else(now_ms);
    let mut b = random_bytes(16);
    for (i, slot) in b.iter_mut().take(6).enumerate() {
        *slot = ((now >> (8 * (5 - i))) & 0xFF) as u8;
    }
    force_v8(&mut b);
    to_uuid_string(&b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ulid_v8_carries_the_timestamp_and_v8_nibbles() {
        let ts = 1_700_000_000_000u64;
        let b = crate::uuid_to_bytes(&gen_ulid_v8(Some(ts))).unwrap();
        let mut prefix = 0u64;
        for &x in &b[..6] {
            prefix = (prefix << 8) | x as u64;
        }
        assert_eq!(prefix, ts & 0xFFFF_FFFF_FFFF);
        assert_eq!(b[6] >> 4, 0x8);
        assert_eq!(b[8] >> 6, 0b10);
    }
}
