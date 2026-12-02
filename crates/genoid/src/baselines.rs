//! Comparison baselines port (src/scripts/baselines.ts).
//! pg_uuid_v8, ULID, ULID-v8, KSUID, Snowflake + random-bit extraction.

use crate::{to_uuid_string, uuid_to_bytes};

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

/// Recover the microsecond timestamp hidden in a pg_uuid_v8 UUID.
pub fn extract_pg_uuid_v8_timestamp(uuid: &str) -> Result<u64, String> {
    let b = uuid_to_bytes(uuid)?;
    let mut enc = 0u64;
    for &byte in b.iter().take(6) {
        enc = (enc << 8) | byte as u64;
    }
    Ok(xor_timestamp(enc))
}

const CROCKFORD: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// 26-char Crockford ULID: 48-bit millisecond timestamp plus 80 random bits.
pub fn gen_ulid(now_ms_opt: Option<u64>) -> String {
    let now = now_ms_opt.unwrap_or_else(now_ms) & ((1u64 << 50) - 1);
    let mut s = String::with_capacity(26);
    let mut t = now;
    let mut ts_chars = [0u8; 10];
    for i in (0..10).rev() {
        ts_chars[i] = CROCKFORD[(t % 32) as usize];
        t /= 32;
    }
    s.push_str(std::str::from_utf8(&ts_chars).unwrap());
    let rnd = random_bytes(10);
    let mut r: u128 = 0;
    for &x in &rnd {
        r = (r << 8) | x as u128;
    }
    let mut rc = [0u8; 16];
    for i in (0..16).rev() {
        rc[i] = CROCKFORD[(r % 32) as usize];
        r /= 32;
    }
    s.push_str(std::str::from_utf8(&rc).unwrap());
    s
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

const BASE62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/// Segment KSUID epoch: 2014-05-13T00:00:00Z as Unix seconds.
pub const KSUID_EPOCH: u64 = 1_400_000_000;

/// 27-char base62 KSUID: 32-bit second timestamp past KSUID_EPOCH plus 128 random bits.
pub fn gen_ksuid(now_sec_opt: Option<u64>) -> String {
    let now = now_sec_opt.unwrap_or_else(|| now_ms() / 1000);
    let ts = now.wrapping_sub(KSUID_EPOCH);
    let mut payload = [0u8; 20];
    for (i, slot) in payload.iter_mut().take(4).enumerate() {
        *slot = ((ts >> (8 * (3 - i))) & 0xFF) as u8;
    }
    let rnd = random_bytes(16);
    payload[4..].copy_from_slice(&rnd);
    let mut num: u128 = 0;
    for &x in &payload {
        num = (num << 8) | x as u128;
    }
    let mut chars = [0u8; 27];
    for i in (0..27).rev() {
        chars[i] = BASE62[(num % 62) as usize];
        num /= 62;
    }
    String::from_utf8(chars.to_vec()).unwrap()
}

static SF_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Twitter Snowflake epoch in milliseconds.
pub const SF_EPOCH: u64 = 1_288_834_974_657;

/// Decimal Snowflake ID: 41-bit millisecond timestamp, 10-bit worker, 12-bit per-process sequence.
pub fn gen_snowflake(worker_id: u64, now_ms_opt: Option<u64>) -> String {
    let now = now_ms_opt.unwrap_or_else(now_ms);
    let ts = now.wrapping_sub(SF_EPOCH) as u128;
    let worker = ((worker_id % 1024) * 4096) as u128;
    let seq = (SF_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 4096) as u128;
    (ts * (1 << 22) + worker + seq).to_string()
}

/// Bit ranges stripped before uniformity analysis: timestamp, version nibble, and variant bits.
pub const TIMESTAMPED_FIXED: [(usize, usize); 3] = [(0, 48), (48, 52), (64, 66)];

/// Random-payload bits of a timestamped UUID, skipping the given fixed ranges.
pub fn extract_random_bits(uuid: &str, fixed: &[(usize, usize)]) -> Result<Vec<u8>, String> {
    let b = uuid_to_bytes(uuid)?;
    let mut bits = Vec::new();
    for i in 0..128 {
        if fixed.iter().any(|&(s, e)| i >= s && i < e) {
            continue;
        }
        let byte = b[i / 8];
        bits.push((byte >> (7 - (i % 8))) & 1);
    }
    Ok(bits)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pg_roundtrip() {
        let ts = 1_700_000_000_000_000u64 & 0xFFFFFFFFFFFF;
        let id = gen_pg_uuid_v8(Some(ts));
        let back = extract_pg_uuid_v8_timestamp(&id).unwrap();
        assert_eq!(back, ts);
    }
    #[test]
    fn ulid_len() {
        assert_eq!(gen_ulid(Some(1_700_000_000_000)).len(), 26);
        let v8 = gen_ulid_v8(Some(1_700_000_000_000));
        assert_eq!(v8.len(), 36);
    }
    #[test]
    fn ksuid_len() {
        assert_eq!(gen_ksuid(Some(1_700_000_000)).len(), 27);
    }
    #[test]
    fn snowflake_monotonic_short() {
        let a: u128 = gen_snowflake(1, Some(1_700_000_000_000)).parse().unwrap();
        let b: u128 = gen_snowflake(1, Some(1_700_000_000_000)).parse().unwrap();
        assert!(b > a);
    }
    #[test]
    fn random_bits_len() {
        let id = gen_pg_uuid_v8(Some(42));
        let bits = extract_random_bits(&id, &TIMESTAMPED_FIXED).unwrap();
        assert_eq!(bits.len(), 128 - 48 - 4 - 2);
    }
}
