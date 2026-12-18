//! UUID formatting, parsing, and hex helpers.

/// Value of one ASCII hex digit (`0-9`, `a-f`, `A-F`); 0 for anything else.
pub fn hex_val(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

/// Byte carrying the version nibble.
pub(crate) const VERSION_BYTE: usize = 6;
/// Byte carrying the variant bits.
pub(crate) const VARIANT_BYTE: usize = 8;
/// Version nibble width.
pub(crate) const VERSION_LEN: usize = 4;
/// Variant prefix width.
pub(crate) const VARIANT_LEN: usize = 2;
/// RFC 9562 version 8 nibble.
pub(crate) const VERSION_8: u8 = 8;
/// RFC 9562 variant prefix (10xx).
pub(crate) const VARIANT_10: u8 = 0b10;
/// First bit of the version nibble.
pub(crate) const VERSION_START: usize = VERSION_BYTE * 8;
/// One past the last bit of the version nibble.
pub(crate) const VERSION_END: usize = VERSION_START + VERSION_LEN;
/// First bit of the variant prefix.
pub(crate) const VARIANT_START: usize = VARIANT_BYTE * 8;
/// One past the last bit of the variant prefix.
pub(crate) const VARIANT_END: usize = VARIANT_START + VARIANT_LEN;
/// Bits forced by the version nibble and variant prefix.
pub(crate) const FORCED_BITS: [usize; 6] = [48, 49, 50, 51, 64, 65];

const fn standard_free_mask() -> [u8; 16] {
    let mut mask = [0xff; 16];
    mask[VERSION_BYTE] &= 0x0f;
    mask[VARIANT_BYTE] &= 0x3f;
    mask
}

/// Bytes of a v8 UUID that carry application bits.
pub const STANDARD_FREE_MASK: [u8; 16] = standard_free_mask();

/// True when the buffer is an RFC 9562 version 8 UUID with the 10xx variant.
pub(crate) fn is_v8(bytes: &[u8]) -> bool {
    bytes.len() >= 9
        && bytes[VERSION_BYTE] >> VERSION_LEN == VERSION_8
        && bytes[VARIANT_BYTE] >> (8 - VARIANT_LEN) == VARIANT_10
}

/// Format 16 bytes as lowercase hyphenated UUID text.
///
/// Panics on fewer than 16 bytes; use try_to_uuid_string for untrusted input.
pub fn to_uuid_string(b: &[u8]) -> String {
    let mut s = String::new();
    write_uuid_string(b, &mut s);
    s
}

/// Format a UUID into an existing buffer, reusing its allocation.
#[inline]
pub fn write_uuid_string(b: &[u8], s: &mut String) {
    assert!(
        b.len() >= 16,
        "toUuidString: expected 16 bytes, got {}",
        b.len()
    );
    let mut src = [0u8; 16];
    src.copy_from_slice(&b[..16]);
    s.clear();
    s.reserve(36);
    // SAFETY: write_hyphenated fills all 36 bytes with ASCII hex and '-',
    // and the length is set only after they are written.
    unsafe {
        let buf = s.as_mut_vec();
        let out = &mut *(buf.as_mut_ptr() as *mut [u8; 36]);
        write_hyphenated(&src, out);
        buf.set_len(36);
    }
}

/// Format a byte slice as lowercase hyphenated UUID text.
///
/// Unlike to_uuid_string this never panics: a slice shorter than 16 bytes is an error.
pub fn try_to_uuid_string(b: &[u8]) -> Result<String, String> {
    if b.len() < 16 {
        return Err(format!(
            "toUuidString: expected at least 16 bytes, got {}",
            b.len()
        ));
    }
    Ok(to_uuid_string(b))
}

/// Parse hyphenated or plain UUID text into 16 bytes; rejects anything that is not 32 hex digits.
pub fn uuid_to_bytes(uuid: &str) -> Result<[u8; 16], String> {
    let sb = uuid.as_bytes();
    if sb.len() == 36 && sb[8] == b'-' && sb[13] == b'-' && sb[18] == b'-' && sb[23] == b'-' {
        return parse_hyphenated(uuid);
    }
    let h: String = uuid.chars().filter(|&c| c != '-').collect();
    if h.len() != 32 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("uuidToBytes: invalid UUID hex string \"{}\"", uuid));
    }
    let hb = h.as_bytes();
    let mut b = [0u8; 16];
    for j in 0..16 {
        b[j] = hex_dec(hb[j * 2]) << 4 | hex_dec(hb[j * 2 + 1]);
    }
    Ok(b)
}

const HEX_DIGITS: [u8; 16] = *b"0123456789abcdef";

const fn hex_pairs() -> [u16; 256] {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let hi = HEX_DIGITS[i >> 4] as u16;
        let lo = HEX_DIGITS[i & 15] as u16;
        table[i] = (hi << 8) | lo;
        i += 1;
    }
    table
}

static HEX_PAIRS: [u16; 256] = hex_pairs();

#[inline(always)]
// shortcut: caller must pre-validate ASCII hexdigit; non-hex input yields garbage.
fn hex_dec(c: u8) -> u8 {
    let d = c.wrapping_sub(b'0');
    let a = (c | 32).wrapping_sub(b'a').wrapping_add(10);
    let is_digit = (d < 10) as u8;
    d.wrapping_mul(is_digit)
        .wrapping_add(a.wrapping_mul(1 - is_digit))
}

#[inline(always)]
fn put_byte(out: &mut [u8], o: usize, byte: u8) {
    out[o..o + 2].copy_from_slice(&HEX_PAIRS[byte as usize].to_be_bytes());
}

/// Format 16 bytes into a 36-byte hyphenated buffer; returns the buffer as `&str`.
pub fn write_hyphenated<'o>(bytes: &[u8; 16], out: &'o mut [u8; 36]) -> &'o str {
    for (i, &b) in bytes.iter().enumerate().take(4) {
        put_byte(out, i * 2, b);
    }
    out[8] = b'-';
    for (i, &b) in bytes[4..6].iter().enumerate() {
        put_byte(out, 9 + i * 2, b);
    }
    out[13] = b'-';
    for (i, &b) in bytes[6..8].iter().enumerate() {
        put_byte(out, 14 + i * 2, b);
    }
    out[18] = b'-';
    for (i, &b) in bytes[8..10].iter().enumerate() {
        put_byte(out, 19 + i * 2, b);
    }
    out[23] = b'-';
    for (i, &b) in bytes[10..16].iter().enumerate() {
        put_byte(out, 24 + i * 2, b);
    }
    // SAFETY: only ASCII hex digits and '-' written above.
    unsafe { std::str::from_utf8_unchecked(out) }
}

/// Parse a 36-byte hyphenated UUID into 16 bytes.
pub fn parse_hyphenated(s: &str) -> Result<[u8; 16], String> {
    let invalid = || format!("uuidToBytes: invalid UUID hex string \"{}\"", s);
    let sb = s.as_bytes();
    if sb.len() != 36 || sb[8] != b'-' || sb[13] != b'-' || sb[18] != b'-' || sb[23] != b'-' {
        return Err(invalid());
    }
    let mut hex = [0u8; 32];
    hex[0..8].copy_from_slice(&sb[0..8]);
    hex[8..12].copy_from_slice(&sb[9..13]);
    hex[12..16].copy_from_slice(&sb[14..18]);
    hex[16..20].copy_from_slice(&sb[19..23]);
    hex[20..32].copy_from_slice(&sb[24..36]);
    if !hex.iter().all(|&c| c.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let mut b = [0u8; 16];
    for j in 0..16 {
        b[j] = hex_dec(hex[j * 2]) << 4 | hex_dec(hex[j * 2 + 1]);
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::{parse_hyphenated, write_hyphenated};

    #[test]
    fn o3_write_and_parse_roundtrip() {
        let bytes: [u8; 16] = [
            0x12, 0x3e, 0x45, 0x67, 0xe8, 0x9b, 0x12, 0xd3, 0xa4, 0x56, 0x42, 0x66, 0x14, 0x17,
            0x40, 0x00,
        ];
        let mut out = [0u8; 36];
        let s = write_hyphenated(&bytes, &mut out);
        assert_eq!(s, "123e4567-e89b-12d3-a456-426614174000");
        assert_eq!(parse_hyphenated(s).unwrap(), bytes);
    }

    #[test]
    fn o3_parse_rejects_bad_hyphens_and_nonhex() {
        assert!(parse_hyphenated("123e4567e89b12d3a45642661417400000").is_err());
        assert!(parse_hyphenated("123e4567-e89b-12d3-a456-42661417400Z").is_err());
        assert!(parse_hyphenated("123e4567_e89b-12d3-a456-426614174000").is_err());
    }
}
