//! Structured (declarative v8 layout) composition framework.

use std::collections::{HashMap, HashSet};

use crate::generators::now_ms;
use crate::rng::fill_random;
use crate::{to_uuid_string, uuid_to_bytes};

#[derive(Debug, Clone, PartialEq, Eq)]
/// How a structured field is populated.
pub enum FieldType {
    /// 48-bit millisecond timestamp field.
    TimestampMs,
    /// Microsecond timestamp field.
    TimestampUs,
    /// Monotonic counter field.
    Counter,
    /// Partition or shard key field.
    Shard,
    /// Node identity field.
    Node,
    /// Process identity field.
    Process,
    /// Constant written at composition time; carries no entropy.
    Fixed,
    /// Unconstrained CSPRNG bits.
    Random,
}

impl std::str::FromStr for FieldType {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "timestamp-ms" => Ok(Self::TimestampMs),
            "timestamp-us" => Ok(Self::TimestampUs),
            "counter" => Ok(Self::Counter),
            "shard" => Ok(Self::Shard),
            "node" => Ok(Self::Node),
            "process" => Ok(Self::Process),
            "fixed" => Ok(Self::Fixed),
            "random" => Ok(Self::Random),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, Default)]
/// Optional per-field value constraint.
pub struct Constraint {
    /// Values the field may take; violations are repaired by bounded redraw.
    pub allowed: Option<Vec<u64>>,
    /// Inclusive lower bound.
    pub min: Option<u64>,
    /// Inclusive upper bound.
    pub max: Option<u64>,
    /// Monotonic counter: only ever advances within a tick.
    pub monotonic: bool,
}

#[derive(Debug, Clone)]
/// One declarative v8 field.
pub struct V8Field {
    /// Field name, unique within the layout.
    pub name: String,
    /// Bit index, MSB-first, in 0..128.
    pub start: usize,
    /// Field width in bits.
    pub length: usize,
    /// How the field is populated.
    pub ftype: FieldType,
    /// Optional value constraint; None means free CSPRNG bits.
    pub constraint: Option<Constraint>,
    /// Constant for Fixed fields.
    pub value: Option<u64>,
}

#[derive(Debug, Clone)]
/// A named declarative v8 layout.
pub struct V8Layout {
    /// Layout name, used in generation-mode and evidence records.
    pub name: String,
    /// Declared fields in composition order.
    pub fields: Vec<V8Field>,
}

fn read_bit(bytes: &[u8], pos: usize) -> u8 {
    (bytes[pos / 8] >> (7 - (pos % 8))) & 1
}
fn write_bit(bytes: &mut [u8], pos: usize, v: u8) {
    let cur = read_bit(bytes, pos);
    if cur == v {
        return;
    }
    let byte = pos / 8;
    let w = 1u8 << (7 - (pos % 8));
    if v == 1 {
        bytes[byte] |= w;
    } else {
        bytes[byte] &= !w;
    }
}

/// Read a field as u128, MSB-first; panics if the field runs past bit 128.
pub fn get_field_value(bytes: &[u8], f: &V8Field) -> u128 {
    assert!(
        f.start + f.length <= 128,
        "field {} exceeds 128-bit UUID",
        f.name
    );
    let mut v: u128 = 0;
    for i in 0..f.length {
        v = (v << 1) | read_bit(bytes, f.start + i) as u128;
    }
    v
}

/// Read a field as u64, MSB-first; overflows (debug: panics) on fields wider than 64 bits.
pub fn read_field_u64(bytes: &[u8], f: &V8Field) -> u64 {
    let mut v: u64 = 0;
    for i in 0..f.length {
        v = (v << 1) | read_bit(bytes, f.start + i) as u64;
    }
    v
}

/// Write a u64 into a field, MSB-first; panics if the field runs past bit 128.
pub fn write_field_value(bytes: &mut [u8], f: &V8Field, mut value: u64) {
    assert!(f.start + f.length <= 128);
    for i in (0..f.length).rev() {
        write_bit(bytes, f.start + i, (value & 1) as u8);
        value >>= 1;
    }
}

/// Copy one field's bits from src into dst.
pub fn copy_field(dst: &mut [u8], src: &[u8], f: &V8Field) {
    assert!(f.start + f.length <= 128);
    for i in 0..f.length {
        write_bit(dst, f.start + i, read_bit(src, f.start + i));
    }
}

/// Stamp version nibble 8 and the RFC 4122 variant bits onto bytes 6 and 8.
pub fn force_version_variant(bytes: &mut [u8]) {
    assert!(bytes.len() >= 9);
    bytes[6] = (bytes[6] % 16) + 0x80;
    bytes[8] = (bytes[8] % 64) + 0x80;
}

/// Reject empty or duplicate names, zero-length or out-of-range fields, min>max ranges, valueless fixed fields, and overlaps.
pub fn validate_layout(layout: &V8Layout) -> Result<(), String> {
    let mut seen = HashSet::new();
    for f in &layout.fields {
        if f.name.is_empty() {
            return Err("field name must be non-empty".into());
        }
        if !seen.insert(f.name.clone()) {
            return Err(format!("duplicate field {}", f.name));
        }
        if f.length == 0 {
            return Err(format!("field {} has zero length", f.name));
        }
        if f.start + f.length > 128 {
            return Err(format!("field {} exceeds 128-bit UUID", f.name));
        }
        if let Some(c) = &f.constraint {
            if let (Some(mn), Some(mx)) = (c.min, c.max) {
                if mn > mx {
                    return Err(format!("field {} min>max", f.name));
                }
            }
        }
        if f.ftype == FieldType::Fixed && f.value.is_none() {
            return Err(format!("fixed field {} needs value", f.name));
        }
    }
    let mut covered = [false; 128];
    for f in &layout.fields {
        for i in 0..f.length {
            if covered[f.start + i] {
                return Err(format!("overlapping field {}", f.name));
            }
            covered[f.start + i] = true;
        }
    }
    Ok(())
}

const NIBBLE_BITS: [usize; 8] = [48, 49, 50, 51, 64, 65, 66, 67];

/// Fill every bit outside declared fields and the version/variant nibble with generated `rand_*` fields.
pub fn complete_layout(name: &str, mut fields: Vec<V8Field>) -> V8Layout {
    let mut covered = [false; 128];
    for f in &fields {
        for i in 0..f.length {
            covered[f.start + i] = true;
        }
    }
    for &i in &NIBBLE_BITS {
        covered[i] = true;
    }
    let mut used: HashSet<String> = fields.iter().map(|f| f.name.clone()).collect();
    let mut i = 0;
    while i < 128 {
        if covered[i] {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < 128 && !covered[j] {
            j += 1;
        }
        let mut nm = format!("rand_{}", i);
        let mut s = 0;
        while used.contains(&nm) {
            s += 1;
            nm = format!("rand_{}_{}", i, s);
        }
        used.insert(nm.clone());
        fields.push(V8Field {
            name: nm,
            start: i,
            length: j - i,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        });
        i = j;
    }
    V8Layout {
        name: name.into(),
        fields,
    }
}

/// True when a value satisfies an allowed-set (and min/max) constraint.
pub fn allowed_ok(c: &Constraint, v: u64) -> bool {
    if let Some(a) = &c.allowed {
        if !a.is_empty() && !a.contains(&v) {
            return false;
        }
    }
    if let Some(mn) = c.min {
        if v < mn {
            return false;
        }
    }
    if let Some(mx) = c.max {
        if v > mx {
            return false;
        }
    }
    true
}

/// Repair violated fields in place, one independent draw per field (monotonic fields skipped, fixed fields written directly, ranges clamped); returns the repair count.
pub fn repair_constraints(
    layout: &V8Layout,
    bytes: &mut [u8],
    mut next_int: impl FnMut(u32) -> u32,
) -> usize {
    let mut repairs = 0;
    for f in &layout.fields {
        let Some(c) = &f.constraint else { continue };
        if c.monotonic {
            continue;
        }
        if f.ftype == FieldType::Fixed {
            let want = f.value.unwrap_or(0);
            if read_field_u64(bytes, f) != want {
                write_field_value(bytes, f, want);
                repairs += 1;
            }
            continue;
        }
        let mut v = read_field_u64(bytes, f);
        let mut changed = false;
        if let Some(a) = &c.allowed {
            if !a.is_empty() && !a.contains(&v) {
                let idx = next_int(a.len() as u32) as usize % a.len();
                v = a[idx];
                changed = true;
            }
        }
        if let Some(mn) = c.min {
            if v < mn {
                v = mn;
                changed = true;
            }
        }
        if let Some(mx) = c.max {
            if v > mx {
                v = mx;
                changed = true;
            }
        }
        if changed {
            write_field_value(bytes, f, v);
            repairs += 1;
        }
    }
    repairs
}

/// Assemble a child by copying each field from parent A or B per bit of `field_select`; then force version/variant.
pub fn compose_structured(
    layout: &V8Layout,
    parent_a: &[u8],
    parent_b: &[u8],
    field_select: u64,
) -> [u8; 16] {
    validate_layout(layout).expect("invalid layout");
    let mut child = [0u8; 16];
    for (fi, f) in layout.fields.iter().enumerate() {
        let take_a = ((field_select >> fi) & 1) == 1;
        let parent = if take_a { parent_a } else { parent_b };
        copy_field(&mut child, parent, f);
    }
    force_version_variant(&mut child);
    child
}

fn apply_timestamp(bytes: &mut [u8], f: &V8Field, now_ms: u64) {
    let space: u128 = 1u128 << f.length.min(64);
    let mut v = (now_ms as u128) % space;
    for i in (0..f.length).rev() {
        write_bit(bytes, f.start + i, (v & 1) as u8);
        v >>= 1;
    }
}

/// Generate one structured UUID from fresh CSPRNG parents with repair.
pub fn gen_structured_single(layout: &V8Layout) -> String {
    gen_structured_many(layout, 1).pop().unwrap()
}

/// Generate one structured UUID with a caller-supplied timestamp (hosts without a clock pass their own time).
pub fn gen_structured_single_at(layout: &V8Layout, now_ms: u64) -> String {
    gen_structured_many_at(layout, 1, now_ms).pop().unwrap()
}

/// Generate `n` structured UUIDs; monotonic counters advance across the batch.
pub fn gen_structured_many(layout: &V8Layout, n: usize) -> Vec<String> {
    gen_structured_many_at(layout, n, now_ms())
}

/// Generate `n` structured UUIDs with a caller-supplied timestamp; monotonic counters advance across the batch.
pub fn gen_structured_many_at(layout: &V8Layout, n: usize, now: u64) -> Vec<String> {
    validate_layout(layout).expect("invalid layout");
    let mut out = Vec::with_capacity(n);
    let mut ctr_state: HashMap<String, u64> = HashMap::new();
    for _ in 0..n {
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        fill_random(&mut a);
        fill_random(&mut b);
        // monotonic counters advance once per emitted ID (not per parent),
        // so composition from either parent yields the same sequence value.
        for f in &layout.fields {
            if f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic) {
                let key = format!("{}:{}", layout.name, f.name);
                let max = if f.length >= 64 {
                    u64::MAX
                } else {
                    (1u64 << f.length) - 1
                };
                let e = ctr_state
                    .entry(key)
                    .or_insert_with(|| read_field_u64(&a, f) % (max / 2 + 1));
                *e = (*e + 1) % (max + 1);
            }
        }
        // populate typed fields in BOTH parents (fixes single-parent bug)
        for parent in [&mut a, &mut b] {
            for f in &layout.fields {
                match f.ftype {
                    FieldType::TimestampMs => apply_timestamp(parent, f, now),
                    FieldType::Fixed => write_field_value(parent, f, f.value.unwrap_or(0)),
                    FieldType::Counter if f.constraint.as_ref().is_some_and(|c| c.monotonic) => {
                        let key = format!("{}:{}", layout.name, f.name);
                        write_field_value(parent, f, ctr_state[&key]);
                    }
                    _ => {}
                }
            }
            let mut tmp = *parent;
            let mut rng_state = (now as u32) ^ 0x9E3779B9;
            let draw = |bound: u32| -> u32 {
                rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
                rng_state % bound.max(1)
            };
            repair_constraints(layout, &mut tmp, draw);
            *parent = tmp;
        }
        let mut sel = [0u8; 8];
        fill_random(&mut sel);
        let field_select = u64::from_le_bytes(sel);
        let mut child = compose_structured(layout, &a, &b, field_select);
        let mut rng_state = field_select as u32 ^ 0x85EBCA6B;
        let draw = |bound: u32| -> u32 {
            rng_state = rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
            rng_state % bound.max(1)
        };
        repair_constraints(layout, &mut child, draw);
        force_version_variant(&mut child);
        out.push(to_uuid_string(&child));
    }
    out
}

/// Shipped dbkey layout: 48-bit timestamp, 8-bit shard (1-5), 16-bit monotonic counter.
pub fn dbkey_layout() -> V8Layout {
    complete_layout(
        "dbkey",
        vec![
            V8Field {
                name: "timestamp".into(),
                start: 0,
                length: 48,
                ftype: FieldType::TimestampMs,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "shard".into(),
                start: 52,
                length: 8,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![1, 2, 3, 4, 5]),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "counter".into(),
                start: 66,
                length: 16,
                ftype: FieldType::Counter,
                constraint: Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

/// Shipped multitenant layout: 12-bit tenant (1-8), 8-bit region (1-4).
pub fn multitenant_layout() -> V8Layout {
    complete_layout(
        "multitenant",
        vec![
            V8Field {
                name: "tenant".into(),
                start: 0,
                length: 12,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some((1..=8).collect()),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "region".into(),
                start: 52,
                length: 8,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![1, 2, 3, 4]),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

/// Shipped eventsourcing layout: 16-bit stream plus 24-bit monotonic sequence.
pub fn eventsourcing_layout() -> V8Layout {
    complete_layout(
        "eventsourcing",
        vec![
            V8Field {
                name: "stream".into(),
                start: 0,
                length: 16,
                ftype: FieldType::Node,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "seq".into(),
                start: 66,
                length: 24,
                ftype: FieldType::Counter,
                constraint: Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

/// Conformance layout exercising range constraints, a fixed field, and a wide random field.
pub fn conformance_layout() -> V8Layout {
    complete_layout(
        "conformance",
        vec![
            V8Field {
                name: "window".into(),
                start: 0,
                length: 12,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    min: Some(100),
                    max: Some(4999),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "kind".into(),
                start: 12,
                length: 4,
                ftype: FieldType::Fixed,
                constraint: None,
                value: Some(9),
            },
            V8Field {
                name: "wide".into(),
                start: 66,
                length: 40,
                ftype: FieldType::Random,
                constraint: None,
                value: None,
            },
        ],
    )
}

/// Generation-plan label used by evidence records; always structured-direct-v8 on Rust.
pub fn get_structured_generation_mode() -> &'static str {
    "structured-direct-v8"
}
/// Read every declared field of a UUID into name → value; rejects malformed UUID text.
pub fn read_structured_map(
    uuid: &str,
    layout: &V8Layout,
) -> Result<std::collections::HashMap<String, u128>, String> {
    let b = uuid_to_bytes(uuid)?;
    let mut map = std::collections::HashMap::new();
    for f in &layout.fields {
        map.insert(f.name.clone(), get_field_value(&b, f));
    }
    Ok(map)
}

#[cfg(test)]
mod at_tests {
    use super::*;
    use crate::uuid_to_bytes;

    #[test]
    fn structured_at_uses_given_timestamp_and_advances_counter() {
        let layout = dbkey_layout();
        let now = 1_700_000_000_000u64;
        let ids = gen_structured_many_at(&layout, 4, now);
        let ts_field = layout
            .fields
            .iter()
            .find(|f| f.name == "timestamp")
            .unwrap();
        let counter = layout.fields.iter().find(|f| f.name == "counter").unwrap();
        let mut prev: Option<u64> = None;
        for id in &ids {
            let b = uuid_to_bytes(id).unwrap();
            assert_eq!(get_field_value(&b, ts_field), (now % (1u64 << 48)) as u128);
            let c = read_field_u64(&b, counter);
            if let Some(p) = prev {
                assert_eq!(c, (p + 1) % 65536, "counter must advance by one per id");
            }
            prev = Some(c);
        }
    }

    #[test]
    fn single_at_matches_shape() {
        let layout = multitenant_layout();
        let b = uuid_to_bytes(&gen_structured_single_at(&layout, 42)).unwrap();
        assert_eq!(b[6] >> 4, 0x8);
        assert_eq!(b[8] >> 6, 0b10);
    }
}
