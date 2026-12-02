//! UUID formatting, parsing, and hex helpers.

const HEX: &[u8; 16] = b"0123456789abcdef";

/// Value of one ASCII hex digit (`0-9`, `a-f`, `A-F`); 0 for anything else.
pub fn hex_val(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

/// Format 16 bytes as lowercase hyphenated UUID text; panics on fewer than 16 bytes.
pub fn to_uuid_string(b: &[u8]) -> String {
    assert!(
        b.len() >= 16,
        "toUuidString: expected 16 bytes, got {}",
        b.len()
    );
    let mut out = [0u8; 36];
    let mut o = 0;
    for (i, &byte) in b.iter().take(16).enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out[o] = b'-';
            o += 1;
        }
        out[o] = HEX[(byte >> 4) as usize];
        out[o + 1] = HEX[(byte & 15) as usize];
        o += 2;
    }
    String::from_utf8(out.to_vec()).expect("hex and dashes are valid UTF-8")
}

/// Parse hyphenated or plain UUID text into 16 bytes; rejects anything that is not 32 hex digits.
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
