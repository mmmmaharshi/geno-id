//! Keyed integrity tags and field encryption for structured layouts.

use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::layout_hash::layout_id;
use crate::structured::{
    read_field_u64, validate_layout, write_field_value, FieldType, V8Field, V8Layout,
};
use crate::{to_uuid_string, uuid_to_bytes};

pub(crate) fn hmac_inner(key: &[u8]) -> ([u8; 64], [u8; 64]) {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let d = Sha256::digest(key);
        k[..32].copy_from_slice(&d);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    k.zeroize();
    (ipad, opad)
}

/// HMAC-SHA256.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let (mut ipad, mut opad) = hmac_inner(key);
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let mut ih = inner.finalize();
    ipad.zeroize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(ih);
    opad.zeroize();
    ih.as_mut_slice().zeroize();
    let oh = outer.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&oh);
    out
}

fn mac_field(layout: &V8Layout) -> Result<&V8Field, String> {
    let macs: Vec<&V8Field> = layout
        .fields
        .iter()
        .filter(|f| f.ftype == FieldType::Mac)
        .collect();
    match macs.as_slice() {
        [one] => Ok(one),
        [] => Err("layout has no mac field".into()),
        _ => Err("layout has more than one mac field".into()),
    }
}

fn tag_value(tag: &[u8; 32], len: usize) -> u64 {
    let v = u64::from_be_bytes(tag[..8].try_into().expect("8 bytes"));
    v >> (64 - len)
}

/// Constant-time equality for byte strings of equal length.
pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut acc = 0u8;
    for (x, y) in a.iter().zip(b) {
        acc |= x ^ y;
    }
    std::hint::black_box(acc) == 0
}

fn constant_time_eq_u64(a: u64, b: u64) -> bool {
    let x = a.to_be_bytes();
    let y = b.to_be_bytes();
    let mut acc = 0u8;
    for i in 0..8 {
        acc |= x[i] ^ y[i];
    }
    acc == 0
}

fn field_mask(layout_tag: &[u8; 16], nonce: &[u8; 16], field: &V8Field, key: &[u8; 32]) -> u64 {
    let mut mask = 0u64;
    let mut produced = 0usize;
    let mut block = 0u32;
    let mut data = Vec::with_capacity(16 + field.name.len() + 4);
    while produced < field.length {
        data.clear();
        data.extend_from_slice(layout_tag);
        data.extend_from_slice(nonce);
        data.extend_from_slice(field.name.as_bytes());
        data.extend_from_slice(&block.to_be_bytes());
        let tag = hmac_sha256(key, &data);
        for i in 0..256 {
            if produced >= field.length {
                break;
            }
            let bit = (tag[i / 8] >> (7 - (i % 8))) & 1;
            mask = (mask << 1) | bit as u64;
            produced += 1;
        }
        block += 1;
    }
    mask
}

/// Write a keyed integrity tag into the layout's mac field.
pub fn seal(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<String, String> {
    validate_layout(layout)?;
    let mac = mac_field(layout)?;
    let mut b = uuid_to_bytes(id)?;
    write_field_value(&mut b, mac, 0);
    let mut data = Vec::with_capacity(32);
    data.extend_from_slice(&layout_id(layout));
    data.extend_from_slice(&b);
    let tag = hmac_sha256(key, &data);
    write_field_value(&mut b, mac, tag_value(&tag, mac.length));
    Ok(to_uuid_string(&b))
}

/// Check the keyed integrity tag.
pub fn verify(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<bool, String> {
    validate_layout(layout)?;
    let mac = mac_field(layout)?;
    let mut b = uuid_to_bytes(id)?;
    let stored = read_field_u64(&b, mac);
    write_field_value(&mut b, mac, 0);
    let mut data = Vec::with_capacity(32);
    data.extend_from_slice(&layout_id(layout));
    data.extend_from_slice(&b);
    let tag = hmac_sha256(key, &data);
    Ok(constant_time_eq_u64(stored, tag_value(&tag, mac.length)))
}

/// Full 256-bit integrity tag over the identifier and layout.
///
/// The UUID mac field is at most 64 bits; this returns the untruncated tag for
/// callers that can store it beside the identifier.
pub fn seal_tag(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<[u8; 32], String> {
    validate_layout(layout)?;
    let mut b = uuid_to_bytes(id)?;
    if let Ok(mac) = mac_field(layout) {
        write_field_value(&mut b, mac, 0);
    }
    let mut data = Vec::with_capacity(32);
    data.extend_from_slice(&layout_id(layout));
    data.extend_from_slice(&b);
    Ok(hmac_sha256(key, &data))
}

/// Constant-time check of a full 256-bit tag from [`seal_tag`].
pub fn verify_tag(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
    tag: &[u8; 32],
) -> Result<bool, String> {
    Ok(ct_eq(&seal_tag(id, layout, key)?, tag))
}

fn mask_inner(b: &mut [u8; 16], layout: &V8Layout, key: &[u8; 32], nonce: &[u8; 16]) {
    let lid = layout_id(layout);
    for f in layout
        .fields
        .iter()
        .filter(|f| f.ftype == FieldType::Encrypted)
    {
        let m = field_mask(&lid, nonce, f, key);
        let v = read_field_u64(b, f);
        write_field_value(b, f, v ^ m);
    }
}

/// XOR every encrypted field with a keyed stream. Apply again to undo.
///
/// The stream is derived from the layout and the non-encrypted part of the ID,
/// so two IDs that agree outside the encrypted fields share a stream. A layout
/// with encrypted fields should also carry a varying field (counter or random).
/// Use [`mask_with_nonce`] when a unique nonce must be guaranteed.
fn mask_derived(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<String, String> {
    validate_layout(layout)?;
    let mut b = uuid_to_bytes(id)?;
    let mut nonce = b;
    for f in layout
        .fields
        .iter()
        .filter(|f| f.ftype == FieldType::Encrypted)
    {
        write_field_value(&mut nonce, f, 0);
    }
    mask_inner(&mut b, layout, key, &nonce);
    Ok(to_uuid_string(&b))
}

/// XOR with the nonce derived from the non-encrypted ID fields.
#[deprecated(note = "use mask_fresh for new data, or mask_with_nonce when carrying a nonce")]
pub fn mask(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<String, String> {
    mask_derived(id, layout, key)
}

/// Mask with a caller-supplied nonce. The nonce must be unique per ID under a
/// key; it is not stored in the UUID, so the caller must keep it for unmasking.
pub fn mask_with_nonce(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
    nonce: &[u8; 16],
) -> Result<String, String> {
    validate_layout(layout)?;
    let mut b = uuid_to_bytes(id)?;
    mask_inner(&mut b, layout, key, nonce);
    Ok(to_uuid_string(&b))
}

/// Mask with a fresh OS-random nonce and return it beside the ciphertext.
///
/// This is the safe default for new data: keep the nonce with the masked ID and
/// pass it to [`unmask_with_nonce`]. The nonce is not stored in the UUID.
pub fn mask_fresh(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
) -> Result<(String, [u8; 16]), String> {
    let mut nonce = [0u8; 16];
    crate::rng::fill_random(&mut nonce);
    let masked = mask_with_nonce(id, layout, key, &nonce)?;
    Ok((masked, nonce))
}

/// Undo mask().
#[deprecated(note = "use unmask_with_nonce with the nonce returned by mask_fresh")]
pub fn unmask(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<String, String> {
    mask_derived(id, layout, key)
}

/// Undo [`mask_with_nonce`] with the same nonce.
pub fn unmask_with_nonce(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
    nonce: &[u8; 16],
) -> Result<String, String> {
    mask_with_nonce(id, layout, key, nonce)
}
