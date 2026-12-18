//! Keyed integrity tags and field encryption for structured layouts.

use sha2::Sha256;
use zeroize::Zeroize;

use crate::layout_hash::layout_id;
use crate::structured::{
    read_field_u64, validate_layout, write_field_value, FieldType, V8Field, V8Layout,
};
use crate::{to_uuid_string, uuid_to_bytes};

const SEAL_DOMAIN: &[u8] = b"genoid-seal-v2\0";
const MASK_DOMAIN: &[u8] = b"genoid-mask-v2\0";
const SEAL_CONTEXT_DOMAIN: &[u8] = b"genoid-seal-v3\0";
const MASK_TAG_DOMAIN: &[u8] = b"genoid-mask-tag-v1\0";

/// HMAC-SHA256 using the RustCrypto construction.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC accepts keys of any length");
    mac.update(data);
    let tag = mac.finalize().into_bytes();
    let mut out = [0u8; 32];
    out.copy_from_slice(&tag);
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

fn field_mask(
    domain: &[u8],
    layout_tag: &[u8; 16],
    nonce: &[u8; 16],
    field: &V8Field,
    key: &[u8; 32],
) -> u64 {
    let mut mask = 0u64;
    let mut produced = 0usize;
    let mut block = 0u32;
    let mut data = Vec::with_capacity(domain.len() + 16 + field.name.len() + 4);
    while produced < field.length {
        data.clear();
        data.extend_from_slice(domain);
        data.extend_from_slice(layout_tag);
        data.extend_from_slice(nonce);
        data.extend_from_slice(field.name.as_bytes());
        data.extend_from_slice(&block.to_be_bytes());
        let mut tag = hmac_sha256(key, &data);
        for i in 0..256 {
            if produced >= field.length {
                break;
            }
            let bit = (tag[i / 8] >> (7 - (i % 8))) & 1;
            mask = (mask << 1) | bit as u64;
            produced += 1;
        }
        tag.zeroize();
        block += 1;
    }
    mask
}

fn tag_message(layout: &V8Layout, b: &[u8; 16], domain: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(domain.len() + 32);
    data.extend_from_slice(domain);
    data.extend_from_slice(&layout_id(layout));
    data.extend_from_slice(b);
    data
}

/// Write a keyed integrity tag into the layout's mac field.
///
/// The field is at most 32 bits in every valid layout. Prefer [`seal_tag`].
#[deprecated(
    note = "the in-UUID MAC is effectively 32 bits; use seal_tag/verify_tag with an out-of-band tag"
)]
pub fn seal(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<String, String> {
    validate_layout(layout)?;
    let mac = mac_field(layout)?;
    let mut b = uuid_to_bytes(id)?;
    write_field_value(&mut b, mac, 0);
    let tag = hmac_sha256(key, &tag_message(layout, &b, SEAL_DOMAIN));
    write_field_value(&mut b, mac, tag_value(&tag, mac.length));
    Ok(to_uuid_string(&b))
}

/// Check the keyed integrity tag. Only the v2, domain-separated tag is accepted.
///
/// The field is at most 32 bits in every valid layout. Prefer [`verify_tag`].
#[deprecated(
    note = "the in-UUID MAC is effectively 32 bits; use seal_tag/verify_tag with an out-of-band tag"
)]
pub fn verify(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<bool, String> {
    verify_domain(id, layout, key, SEAL_DOMAIN)
}

/// Check the unprefixed legacy tag. Use only to read data written before v2.
pub fn verify_legacy(id: &str, layout: &V8Layout, key: &[u8; 32]) -> Result<bool, String> {
    verify_domain(id, layout, key, b"")
}

fn verify_domain(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
    domain: &[u8],
) -> Result<bool, String> {
    validate_layout(layout)?;
    let mac = mac_field(layout)?;
    let mut b = uuid_to_bytes(id)?;
    let stored = read_field_u64(&b, mac);
    write_field_value(&mut b, mac, 0);
    let tag = hmac_sha256(key, &tag_message(layout, &b, domain));
    Ok(constant_time_eq_u64(stored, tag_value(&tag, mac.length)))
}

fn tag_message_ctx(layout: &V8Layout, b: &[u8; 16], context: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(SEAL_CONTEXT_DOMAIN.len() + 36 + context.len());
    data.extend_from_slice(SEAL_CONTEXT_DOMAIN);
    data.extend_from_slice(&layout_id(layout));
    data.extend_from_slice(&(context.len() as u32).to_be_bytes());
    data.extend_from_slice(context);
    data.extend_from_slice(b);
    data
}

/// Seal with an authenticated context (for example a relational policy hash).
pub fn seal_with_context(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
    context: &[u8],
) -> Result<String, String> {
    validate_layout(layout)?;
    let mac = mac_field(layout)?;
    let mut b = uuid_to_bytes(id)?;
    write_field_value(&mut b, mac, 0);
    let tag = hmac_sha256(key, &tag_message_ctx(layout, &b, context));
    write_field_value(&mut b, mac, tag_value(&tag, mac.length));
    Ok(to_uuid_string(&b))
}

/// Check a tag written by [`seal_with_context`] with the same context.
pub fn verify_with_context(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
    context: &[u8],
) -> Result<bool, String> {
    validate_layout(layout)?;
    let mac = mac_field(layout)?;
    let mut b = uuid_to_bytes(id)?;
    let stored = read_field_u64(&b, mac);
    write_field_value(&mut b, mac, 0);
    let tag = hmac_sha256(key, &tag_message_ctx(layout, &b, context));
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
    Ok(hmac_sha256(key, &tag_message(layout, &b, SEAL_DOMAIN)))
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

/// Check an unprefixed legacy full tag. Use only for data written before v2.
pub fn verify_tag_legacy(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
    tag: &[u8; 32],
) -> Result<bool, String> {
    validate_layout(layout)?;
    let mut b = uuid_to_bytes(id)?;
    if let Ok(mac) = mac_field(layout) {
        write_field_value(&mut b, mac, 0);
    }
    Ok(ct_eq(&hmac_sha256(key, &tag_message(layout, &b, b"")), tag))
}

fn mask_inner(
    b: &mut [u8; 16],
    layout: &V8Layout,
    key: &[u8; 32],
    nonce: &[u8; 16],
    domain: &[u8],
) {
    let lid = layout_id(layout);
    for f in layout
        .fields
        .iter()
        .filter(|f| f.ftype == FieldType::Encrypted)
    {
        let mut m = field_mask(domain, &lid, nonce, f, key);
        let v = read_field_u64(b, f);
        write_field_value(b, f, v ^ m);
        m.zeroize();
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
    mask_inner(&mut b, layout, key, &nonce, b"");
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
    mask_inner(&mut b, layout, key, nonce, MASK_DOMAIN);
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

/// Authenticated mask output: ciphertext, nonce and full 256-bit tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedMask {
    /// Masked UUID text.
    pub id: String,
    /// Nonce used for the keystream.
    pub nonce: [u8; 16],
    /// HMAC-SHA256 over the domain, layout, nonce and masked UUID.
    pub tag: [u8; 32],
}

fn mask_tag(layout: &V8Layout, key: &[u8; 32], nonce: &[u8; 16], masked: &[u8; 16]) -> [u8; 32] {
    let mut data = Vec::with_capacity(MASK_TAG_DOMAIN.len() + 48);
    data.extend_from_slice(MASK_TAG_DOMAIN);
    data.extend_from_slice(&layout_id(layout));
    data.extend_from_slice(nonce);
    data.extend_from_slice(masked);
    hmac_sha256(key, &data)
}

/// Encrypt-then-MAC masking with a fresh nonce and a full-length tag.
pub fn mask_authenticated(
    id: &str,
    layout: &V8Layout,
    key: &[u8; 32],
) -> Result<AuthenticatedMask, String> {
    let mut nonce = [0u8; 16];
    crate::rng::fill_random(&mut nonce);
    let masked = mask_with_nonce(id, layout, key, &nonce)?;
    let bytes = uuid_to_bytes(&masked)?;
    let tag = mask_tag(layout, key, &nonce, &bytes);
    Ok(AuthenticatedMask {
        id: masked,
        nonce,
        tag,
    })
}

/// Verify then decrypt an [`AuthenticatedMask`].
pub fn unmask_authenticated(
    m: &AuthenticatedMask,
    layout: &V8Layout,
    key: &[u8; 32],
) -> Result<String, String> {
    let bytes = uuid_to_bytes(&m.id)?;
    if !ct_eq(&mask_tag(layout, key, &m.nonce, &bytes), &m.tag) {
        return Err("mask tag does not verify".into());
    }
    unmask_with_nonce(&m.id, layout, key, &m.nonce)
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
