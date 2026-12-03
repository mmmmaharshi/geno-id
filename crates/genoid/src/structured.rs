//! Structured (declarative v8 layout) composition framework.

use std::collections::HashSet;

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
    // version (48..52) and variant (64..66) bits are forced at composition;
    // a declared field covering them would read back corrupted.
    const FORCED_BITS: [usize; 6] = [48, 49, 50, 51, 64, 65];
    for f in &layout.fields {
        for &i in &FORCED_BITS {
            if i >= f.start && i < f.start + f.length {
                return Err(format!(
                    "field {} covers forced version/variant bit {}",
                    f.name, i
                ));
            }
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
    let mut w = u128::from_be_bytes(bytes[..16].try_into().expect("repair needs 16 bytes"));
    let mut repairs = 0;
    let mut dirty = false;
    for f in &layout.fields {
        let Some(c) = &f.constraint else { continue };
        if c.monotonic {
            continue;
        }
        let m = mask_u128(f.length);
        let s = shift_u128(f.start, f.length);
        let get = (w >> s) & m;
        if f.ftype == FieldType::Fixed {
            let want = f.value.unwrap_or(0) as u128 & m;
            if get != want {
                w = (w & !(m << s)) | (want << s);
                repairs += 1;
                dirty = true;
            }
            continue;
        }
        let mut v = get as u64;
        let mut changed = false;
        if let Some(a) = &c.allowed {
            if !a.is_empty() && !a.contains(&v) {
                let idx = next_int(a.len() as u32) as usize % a.len();
                v = a[idx];
                changed = true;
            }
        }
        match (c.min, c.max) {
            (Some(mn), Some(mx)) => {
                let cv = v.clamp(mn, mx);
                if cv != v {
                    v = cv;
                    changed = true;
                }
            }
            (Some(mn), None) => {
                if v < mn {
                    v = mn;
                    changed = true;
                }
            }
            (None, Some(mx)) => {
                if v > mx {
                    v = mx;
                    changed = true;
                }
            }
            (None, None) => {}
        }
        if changed {
            w = (w & !(m << s)) | ((v as u128 & m) << s);
            repairs += 1;
            dirty = true;
        }
    }
    if dirty {
        bytes[..16].copy_from_slice(&w.to_be_bytes());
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
    let compiled = CompiledLayout::new(layout).expect("invalid layout");
    compose_structured_compiled(&compiled, parent_a, parent_b, field_select)
}

/// Precomputed per-field masks/shifts for the composition hot loop.
pub struct CompiledLayout {
    fields: Vec<(u128, u32)>,
}

impl CompiledLayout {
    /// Validate once (names, ranges, fixed values, occupied-bit overlaps, forced bits) then freeze masks/shifts.
    pub fn new(layout: &V8Layout) -> Result<Self, String> {
        validate_layout(layout)?;
        Ok(Self {
            fields: layout
                .fields
                .iter()
                .map(|f| (mask_u128(f.length), shift_u128(f.start, f.length)))
                .collect(),
        })
    }
}

/// Compose from precomputed masks/shifts with integer ops only; no validation, no sets.
pub fn compose_structured_compiled(
    compiled: &CompiledLayout,
    parent_a: &[u8],
    parent_b: &[u8],
    field_select: u64,
) -> [u8; 16] {
    assert_eq!(parent_a.len(), 16, "compose needs 16-byte parents");
    assert_eq!(parent_b.len(), 16, "compose needs 16-byte parents");
    let wa = u128::from_be_bytes(parent_a[..16].try_into().unwrap());
    let wb = u128::from_be_bytes(parent_b[..16].try_into().unwrap());
    let mut child = 0u128;
    for (fi, &(m, s)) in compiled.fields.iter().enumerate() {
        let w = if ((field_select >> fi) & 1) == 1 {
            wa
        } else {
            wb
        };
        child |= ((w >> s) & m) << s;
    }
    let mut out = child.to_be_bytes();
    force_version_variant(&mut out);
    out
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

/// Bit mask with the low `len` bits set; saturates for full-width fields.
fn mask_u128(len: usize) -> u128 {
    if len >= 128 {
        u128::MAX
    } else {
        (1u128 << len) - 1
    }
}

/// Right-shift placing an MSB-first field at `start` of width `len` in a u128 word.
fn shift_u128(start: usize, len: usize) -> u32 {
    (128 - (start + len)) as u32
}

/// Batched OS randomness: one syscall per 256 IDs instead of three per ID.
struct RandBuf {
    buf: Vec<u8>,
    pos: usize,
}

impl RandBuf {
    fn new(cap_ids: usize) -> Self {
        let mut buf = vec![0u8; 40 * cap_ids.clamp(1, 256)];
        fill_random(&mut buf);
        Self { buf, pos: 0 }
    }
    fn take(&mut self, n: usize) -> &[u8] {
        if self.pos + n > self.buf.len() {
            fill_random(&mut self.buf);
            self.pos = 0;
        }
        let s = self.pos;
        self.pos += n;
        &self.buf[s..s + n]
    }
}

/// Generate `n` structured UUIDs with a caller-supplied timestamp; monotonic counters advance across the batch.
pub fn gen_structured_many_at(layout: &V8Layout, n: usize, now: u64) -> Vec<String> {
    let compiled = CompiledLayout::new(layout).expect("invalid layout");
    let mut out = Vec::with_capacity(n);
    // counter plan: field index + rollover max, state in a plain vec (no hash/format per ID).
    let mut ctr_plan: Vec<(usize, u64)> = Vec::new();
    let mut ctr_slot: Vec<Option<usize>> = vec![None; layout.fields.len()];
    for (i, f) in layout.fields.iter().enumerate() {
        if f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic) {
            let max = if f.length >= 64 {
                u64::MAX
            } else {
                (1u64 << f.length) - 1
            };
            ctr_slot[i] = Some(ctr_plan.len());
            ctr_plan.push((i, max));
        }
    }
    let mut ctr_state: Vec<u64> = vec![0; ctr_plan.len()];
    let mut ctr_init = false;
    let mut rand = RandBuf::new(n);
    for _ in 0..n {
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        a.copy_from_slice(rand.take(16));
        b.copy_from_slice(rand.take(16));
        // monotonic counters advance once per emitted ID (not per parent),
        // so composition from either parent yields the same sequence value.
        if !ctr_plan.is_empty() {
            if !ctr_init {
                for (k, &(fi, max)) in ctr_plan.iter().enumerate() {
                    ctr_state[k] = read_field_u64(&a, &layout.fields[fi]) % (max / 2 + 1);
                }
                ctr_init = true;
            }
            for (k, &(_, max)) in ctr_plan.iter().enumerate() {
                ctr_state[k] = (ctr_state[k] + 1) % (max + 1);
            }
        }
        // populate typed fields in BOTH parents (fixes single-parent bug)
        for parent in [&mut a, &mut b] {
            let mut w = u128::from_be_bytes(*parent);
            for (fi, f) in layout.fields.iter().enumerate() {
                match f.ftype {
                    FieldType::TimestampMs => {
                        let m = mask_u128(f.length);
                        let s = shift_u128(f.start, f.length);
                        w = (w & !(m << s)) | ((now as u128 & m) << s);
                    }
                    FieldType::Fixed => {
                        let m = mask_u128(f.length);
                        let s = shift_u128(f.start, f.length);
                        w = (w & !(m << s)) | ((f.value.unwrap_or(0) as u128 & m) << s);
                    }
                    FieldType::Counter => {
                        if let Some(k) = ctr_slot[fi] {
                            let m = mask_u128(f.length);
                            let s = shift_u128(f.start, f.length);
                            w = (w & !(m << s)) | ((ctr_state[k] as u128 & m) << s);
                        }
                    }
                    _ => {}
                }
            }
            *parent = w.to_be_bytes();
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
        sel.copy_from_slice(rand.take(8));
        let field_select = u64::from_le_bytes(sel);
        let mut child = compose_structured_compiled(&compiled, &a, &b, field_select);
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
    validate_layout(layout)?;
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
    fn compiled_compose_matches_uncompiled() {
        let layout = dbkey_layout();
        let compiled = CompiledLayout::new(&layout).unwrap();
        let a = [0xABu8; 16];
        let b = [0x34u8; 16];
        for sel in [0u64, 1, 0xFF, 0x1234_5678_9ABC_DEF0] {
            assert_eq!(
                compose_structured_compiled(&compiled, &a, &b, sel),
                compose_structured(&layout, &a, &b, sel)
            );
        }
    }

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
