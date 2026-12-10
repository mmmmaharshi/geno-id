//! Canonical layout hashing: the content address every registry key derives from.

use sha2::{Digest, Sha256};

use crate::structured::{Constraint, FieldType, V8Layout};

fn put_u32(h: &mut Sha256, v: u32) {
    h.update(v.to_be_bytes());
}

fn put_u64(h: &mut Sha256, v: u64) {
    h.update(v.to_be_bytes());
}

fn put_str(h: &mut Sha256, s: &str) {
    put_u32(h, s.len() as u32);
    h.update(s.as_bytes());
}

pub(crate) fn type_tag(t: &FieldType) -> u8 {
    match t {
        FieldType::TimestampMs => 1,
        FieldType::TimestampUs => 2,
        FieldType::Counter => 3,
        FieldType::Shard => 4,
        FieldType::Node => 5,
        FieldType::Process => 6,
        FieldType::Fixed => 7,
        FieldType::Random => 8,
        FieldType::Mac => 9,
        FieldType::Encrypted => 10,
    }
}

fn put_constraint(h: &mut Sha256, c: Option<&Constraint>) {
    let Some(c) = c else {
        h.update([0u8]);
        return;
    };
    h.update([1u8]);
    match &c.allowed {
        None => h.update([0u8]),
        Some(a) => {
            h.update([1u8]);
            put_u32(h, a.len() as u32);
            for &v in a {
                put_u64(h, v);
            }
        }
    }
    match c.min {
        None => h.update([0u8]),
        Some(v) => {
            h.update([1u8]);
            put_u64(h, v);
        }
    }
    match c.max {
        None => h.update([0u8]),
        Some(v) => {
            h.update([1u8]);
            put_u64(h, v);
        }
    }
    h.update([c.monotonic as u8]);
}

/// Stable 128-bit fingerprint of a layout declaration.
///
/// The encoding is canonical: field declaration order, names, offsets,
/// widths, types, constraints, and fixed values are all covered. Two layouts
/// with different bytes at any of those positions get different IDs.
pub fn layout_id(layout: &V8Layout) -> [u8; 16] {
    let mut h = Sha256::new();
    h.update(b"genoid-layout-v1\0");
    put_str(&mut h, &layout.name);
    put_u32(&mut h, layout.fields.len() as u32);
    for f in &layout.fields {
        put_str(&mut h, &f.name);
        put_u32(&mut h, f.start as u32);
        put_u32(&mut h, f.length as u32);
        h.update([type_tag(&f.ftype)]);
        put_constraint(&mut h, f.constraint.as_ref());
        match f.value {
            None => h.update([0u8]),
            Some(v) => {
                h.update([1u8]);
                put_u64(&mut h, v);
            }
        }
    }
    let d = h.finalize();
    let mut out = [0u8; 16];
    out.copy_from_slice(&d[..16]);
    out
}

/// Lowercase hex form of layout_id.
pub fn layout_id_hex(layout: &V8Layout) -> String {
    use std::fmt::Write;
    let id = layout_id(layout);
    let mut s = String::with_capacity(32);
    for b in id {
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}
