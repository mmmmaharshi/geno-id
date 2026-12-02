//! Miscellaneous public utilities: worker IDs, time split, stego, integrity tags.

/// Derive a 16-bit worker id as FNV-1a over dotted IPv4 text, modulo 65536; rejects malformed addresses.
pub fn derive_worker_id(ipv4: &str) -> Result<u16, String> {
    let parts: Vec<&str> = ipv4.split('.').collect();
    if parts.len() != 4 {
        return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4));
    }
    for p in &parts {
        if p.is_empty() {
            return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4));
        }
        if p.len() > 1 && p.starts_with('0') {
            return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4));
        }
        if !p.bytes().all(|c| c.is_ascii_digit()) {
            return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4));
        }
        let v: u32 = p
            .parse()
            .map_err(|_| format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4))?;
        if v > 255 {
            return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4));
        }
    }
    let mut h: u32 = 2_166_136_261;
    for &ch in ipv4.as_bytes() {
        h = (h ^ (ch as u32)).wrapping_mul(16_777_619);
    }
    Ok((h % 65_536) as u16)
}

/// Split finite non-negative milliseconds into whole ms and a 12-bit sub-millisecond fraction.
pub fn split_ms_frac(float_ms: f64) -> Result<(u64, u16), String> {
    if !float_ms.is_finite() || float_ms < 0.0 {
        return Err(format!(
            "splitMsFrac: expected finite ms >= 0, got {}",
            float_ms
        ));
    }
    let ms = float_ms.trunc() as u64;
    let frac = (((float_ms - ms as f64) * 4096.0).trunc() as u64 % 4096) as u16;
    Ok((ms, frac))
}

fn stego_keystream(seed: &str, n: usize) -> Vec<u8> {
    let mut h: u32 = 2_166_136_261;
    for &b in seed.as_bytes() {
        h = (h ^ ((b as u32) % 256)).wrapping_mul(16_777_619);
    }
    let mut s: u32 = if h == 0 { 1 } else { h };
    let mut out = vec![0u8; n];
    for byte in out.iter_mut() {
        s ^= s.wrapping_shl(13);
        s ^= s.wrapping_shr(17);
        s ^= s.wrapping_shl(5);
        *byte = (s % 256) as u8;
    }
    out
}

/// XOR-mask a sub-48-bit timestamp with a keyed stream into 6 bytes.
pub fn stego_seal(ms: u64, seed: &str) -> Result<[u8; 6], String> {
    if ms >= (1u64 << 48) {
        return Err(format!("stegoSeal: ms out of 48-bit range: {}", ms));
    }
    let ks = stego_keystream(seed, 6);
    let mut out = [0u8; 6];
    for i in 0..6 {
        let shift = 8 * (5 - i);
        out[i] = (((ms >> shift) & 0xFF) as u8) ^ ks[i];
    }
    Ok(out)
}

/// Recover a timestamp sealed with the same seed; expects exactly 6 bytes.
pub fn stego_open(sealed: &[u8], seed: &str) -> Result<u64, String> {
    if sealed.len() != 6 {
        return Err(format!("stegoOpen: expected 6 bytes, got {}", sealed.len()));
    }
    let ks = stego_keystream(seed, 6);
    let mut ms: u64 = 0;
    for i in 0..6 {
        ms = ms * 256 + (sealed[i] ^ ks[i]) as u64;
    }
    Ok(ms)
}

/// Keyed 32-bit FNV-1a integrity tag (not a MAC); needs a non-empty key.
pub fn experimental_integrity_tag(data: &[u8], key: &[u8]) -> Result<u32, String> {
    if key.is_empty() {
        return Err("experimentalIntegrityTag: key must not be empty".into());
    }
    let mut h: u32 = 2_166_136_261;
    for (i, &b) in data.iter().enumerate() {
        h = (h ^ ((b ^ key[i % key.len()]) as u32)).wrapping_mul(16_777_619);
    }
    Ok(h)
}

/// Recompute the integrity tag and compare it in one step.
pub fn experimental_integrity_verify(data: &[u8], key: &[u8], tag: u32) -> Result<bool, String> {
    if key.is_empty() {
        return Err("experimentalIntegrityVerify: key must not be empty".into());
    }
    Ok(experimental_integrity_tag(data, key)? == tag)
}

#[cfg(test)]
mod util_tests {
    use super::*;
    #[test]
    fn worker_id_deterministic() {
        let a = derive_worker_id("192.168.1.1").unwrap();
        let b = derive_worker_id("192.168.1.1").unwrap();
        assert_eq!(a, b);
        assert!(derive_worker_id("999.1.1.1").is_err());
        assert!(derive_worker_id("01.2.3.4").is_err());
    }
    #[test]
    fn split_frac_known() {
        let (ms, frac) = split_ms_frac(1234.5).unwrap();
        assert_eq!(ms, 1234);
        assert_eq!(frac, 2048);
        assert!(split_ms_frac(-1.0).is_err());
    }
    #[test]
    fn stego_roundtrip() {
        for &ms in &[0u64, 1, 42, 1_700_000_000_000] {
            let sealed = stego_seal(ms, "seed").unwrap();
            assert_eq!(stego_open(&sealed, "seed").unwrap(), ms);
        }
        assert!(stego_seal(1u64 << 48, "s").is_err());
    }
    #[test]
    fn integrity_roundtrip() {
        let tag = experimental_integrity_tag(b"hello", b"key").unwrap();
        assert!(experimental_integrity_verify(b"hello", b"key", tag).unwrap());
        assert!(!experimental_integrity_verify(b"bye", b"key", tag).unwrap());
        assert!(experimental_integrity_tag(b"x", b"").is_err());
    }
}
