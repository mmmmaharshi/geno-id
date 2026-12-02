//! UUID formatting, parsing, and hex helpers.

const HEX: &[u8; 16] = b"0123456789abcdef";

pub fn hex_val(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

pub fn to_uuid_string(b: &[u8]) -> String {
    assert!(
        b.len() >= 16,
        "toUuidString: expected 16 bytes, got {}",
        b.len()
    );
    let mut s = String::with_capacity(36);
    for (i, byte) in b.iter().take(16).enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            s.push('-');
        }
        s.push(HEX[(byte >> 4) as usize] as char);
        s.push(HEX[(byte & 15) as usize] as char);
    }
    s
}

pub fn uuid_to_bytes(uuid: &str) -> Result<[u8; 16], String> {
    let h: String = uuid.chars().filter(|&c| c != '-').collect();
    if h.len() != 32 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("uuidToBytes: invalid UUID hex string \"{}\"", uuid));
    }
    let hb = h.as_bytes();
    let mut b = [0u8; 16];
    for j in 0..16 {
        let hi = hex_val(hb[j * 2]) as u16;
        let lo = hex_val(hb[j * 2 + 1]) as u16;
        b[j] = (hi * 16 + lo) as u8;
    }
    Ok(b)
}
