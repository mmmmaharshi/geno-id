//! Structured (declarative v8 layout) composition framework.

use std::collections::HashSet;

use crate::bits::{mask_u128, mask_u64};
use crate::bitstream::{uniform_below, BitReservoir};
use crate::bounded::{bounded_u128, bounded_u64};
use crate::generators::now_ms;
use crate::rng::{BufferedEntropy, Entropy, OsRng};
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
    /// Keyed integrity tag written by seal().
    Mac,
    /// Field encrypted by mask().
    Encrypted,
}

impl FieldType {
    /// Every field type, in declaration order.
    pub const ALL: [FieldType; 10] = [
        FieldType::TimestampMs,
        FieldType::TimestampUs,
        FieldType::Counter,
        FieldType::Shard,
        FieldType::Node,
        FieldType::Process,
        FieldType::Fixed,
        FieldType::Random,
        FieldType::Mac,
        FieldType::Encrypted,
    ];

    /// Stable byte tag used by layout hashing and registry encoding.
    pub(crate) fn tag(&self) -> u8 {
        match self {
            Self::TimestampMs => 1,
            Self::TimestampUs => 2,
            Self::Counter => 3,
            Self::Shard => 4,
            Self::Node => 5,
            Self::Process => 6,
            Self::Fixed => 7,
            Self::Random => 8,
            Self::Mac => 9,
            Self::Encrypted => 10,
        }
    }

    /// Inverse of the byte tag.
    pub(crate) fn from_tag(tag: u8) -> Result<Self, String> {
        Ok(match tag {
            1 => Self::TimestampMs,
            2 => Self::TimestampUs,
            3 => Self::Counter,
            4 => Self::Shard,
            5 => Self::Node,
            6 => Self::Process,
            7 => Self::Fixed,
            8 => Self::Random,
            9 => Self::Mac,
            10 => Self::Encrypted,
            _ => return Err(format!("unknown field type tag {tag}")),
        })
    }

    /// Stable wire name used by layouts, traces, and the JSON bridge.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TimestampMs => "timestamp-ms",
            Self::TimestampUs => "timestamp-us",
            Self::Counter => "counter",
            Self::Shard => "shard",
            Self::Node => "node",
            Self::Process => "process",
            Self::Fixed => "fixed",
            Self::Random => "random",
            Self::Mac => "mac",
            Self::Encrypted => "encrypted",
        }
    }
}

impl std::str::FromStr for FieldType {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL.into_iter().find(|t| t.as_str() == s).ok_or(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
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

/// Read a field as u128, MSB-first.
///
/// Returns 0 when the geometry is invalid (field past bit 128) or the buffer is
/// shorter than 16 bytes, so untrusted layouts and short columns cannot abort.
pub fn get_field_value(bytes: &[u8], f: &V8Field) -> u128 {
    if !geometry_ok(bytes, f) {
        return 0;
    }
    let mut v: u128 = 0;
    for i in 0..f.length {
        v = (v << 1) | read_bit(bytes, f.start + i) as u128;
    }
    v
}

/// Read a field as u64, MSB-first; keeps the low 64 bits of wider fields.
///
/// Returns 0 when the geometry is invalid or the buffer is shorter than 16 bytes.
pub fn read_field_u64(bytes: &[u8], f: &V8Field) -> u64 {
    if !geometry_ok(bytes, f) {
        return 0;
    }
    let mut v: u64 = 0;
    for i in 0..f.length {
        v = (v << 1) | read_bit(bytes, f.start + i) as u64;
    }
    v
}

/// Write a u64 into a field, MSB-first.
///
/// Does nothing when the geometry is invalid or the buffer is shorter than 16 bytes.
pub fn write_field_value(bytes: &mut [u8], f: &V8Field, mut value: u64) {
    if !geometry_ok(bytes, f) {
        return;
    }
    for i in (0..f.length).rev() {
        write_bit(bytes, f.start + i, (value & 1) as u8);
        value >>= 1;
    }
}

/// Copy one field's bits from src into dst.
///
/// Does nothing when the geometry is invalid or either buffer is shorter than 16 bytes.
pub fn copy_field(dst: &mut [u8], src: &[u8], f: &V8Field) {
    if !geometry_ok(src, f) || dst.len() < 16 {
        return;
    }
    for i in 0..f.length {
        write_bit(dst, f.start + i, read_bit(src, f.start + i));
    }
}

/// Stamp a version nibble and the RFC 4122 variant bits onto bytes 6 and 8.
///
/// Does nothing on a buffer shorter than 9 bytes.
pub fn stamp_version_variant(bytes: &mut [u8], version: u8) {
    if bytes.len() < 9 {
        return;
    }
    bytes[crate::uuid::VERSION_BYTE] = (bytes[crate::uuid::VERSION_BYTE]
        % (1 << crate::uuid::VERSION_LEN))
        + (version << crate::uuid::VERSION_LEN);
    bytes[crate::uuid::VARIANT_BYTE] = (bytes[crate::uuid::VARIANT_BYTE]
        % (1 << (8 - crate::uuid::VARIANT_LEN)))
        + (crate::uuid::VARIANT_10 << (8 - crate::uuid::VARIANT_LEN));
}

/// Stamp version nibble 8 and the RFC 4122 variant bits onto bytes 6 and 8.
pub fn force_version_variant(bytes: &mut [u8]) {
    stamp_version_variant(bytes, 8);
}

/// True when the field lies inside a full 16-byte UUID.
#[inline]
fn geometry_ok(bytes: &[u8], f: &V8Field) -> bool {
    bytes.len() >= 16 && f.length > 0 && f.start.saturating_add(f.length) <= 128
}

/// Reject empty or duplicate names, zero-length or out-of-range fields, min>max ranges, valueless fixed fields, and overlaps.
pub fn validate_layout(layout: &V8Layout) -> Result<(), String> {
    if layout.fields.len() > 64 {
        return Err("a layout may declare at most 64 fields".into());
    }
    for (fi, f) in layout.fields.iter().enumerate() {
        if f.name.is_empty() {
            return Err("field name must be non-empty".into());
        }
        if layout.fields[..fi].iter().any(|g| g.name == f.name) {
            return Err(format!("duplicate field {}", f.name));
        }
        if f.length == 0 {
            return Err(format!("field {} has zero length", f.name));
        }
        if f.start.checked_add(f.length).is_none_or(|end| end > 128) {
            return Err(format!("field {} exceeds 128-bit UUID", f.name));
        }
        let field_max = mask_u64(f.length);
        if matches!(
            f.ftype,
            FieldType::Counter | FieldType::TimestampMs | FieldType::TimestampUs
        ) && f.length > 64
        {
            return Err(format!(
                "field {}: type {:?} is 64-bit at most",
                f.name, f.ftype
            ));
        }
        if let Some(c) = &f.constraint {
            if c.monotonic && f.ftype != FieldType::Counter {
                return Err(format!(
                    "field {}: monotonic requires a counter field",
                    f.name
                ));
            }
            if f.length > 64 && (c.allowed.is_some() || c.min.is_some() || c.max.is_some()) {
                return Err(format!(
                    "field {}: constraints on fields wider than 64 bits are unsupported",
                    f.name
                ));
            }
            if let (Some(mn), Some(mx)) = (c.min, c.max) {
                if mn > mx {
                    return Err(format!("field {} min>max", f.name));
                }
            }
            if let Some(mn) = c.min {
                if mn > field_max {
                    return Err(format!("field {}: min {} exceeds width", f.name, mn));
                }
            }
            if let Some(mx) = c.max {
                if mx > field_max {
                    return Err(format!("field {}: max {} exceeds width", f.name, mx));
                }
            }
            if let Some(a) = &c.allowed {
                if a.is_empty() {
                    return Err(format!("field {}: allowed set must not be empty", f.name));
                }
                let mut seen = HashSet::new();
                for &v in a {
                    if !seen.insert(v) {
                        return Err(format!("field {}: duplicate allowed value {}", f.name, v));
                    }
                    if v > field_max {
                        return Err(format!(
                            "field {}: allowed value {} exceeds width",
                            f.name, v
                        ));
                    }
                    if c.min.is_some_and(|mn| v < mn) || c.max.is_some_and(|mx| v > mx) {
                        return Err(format!(
                            "field {}: allowed value {} outside min/max",
                            f.name, v
                        ));
                    }
                }
            }
        }
        if f.ftype == FieldType::Fixed {
            let v = f
                .value
                .ok_or_else(|| format!("fixed field {} needs value", f.name))?;
            if v > field_max {
                return Err(format!("fixed field {} value {} exceeds width", f.name, v));
            }
        }
        if f.ftype == FieldType::Mac && f.length != 32 && f.length != 64 {
            return Err(format!("mac field {} must be 32 or 64 bits", f.name));
        }
        if f.ftype == FieldType::Encrypted && f.length > 64 {
            return Err(format!("encrypted field {} is 64 bits at most", f.name));
        }
        if matches!(f.ftype, FieldType::Mac | FieldType::Encrypted) && f.constraint.is_some() {
            return Err(format!(
                "field {} is populated by seal/mask and cannot carry a constraint",
                f.name
            ));
        }
        if matches!(f.ftype, FieldType::Mac | FieldType::Encrypted) && f.value.is_some() {
            return Err(format!("field {} cannot carry a fixed value", f.name));
        }
        if matches!(f.ftype, FieldType::TimestampMs | FieldType::TimestampUs)
            && f.constraint.is_some()
        {
            return Err(format!(
                "field {}: timestamp fields cannot carry constraints",
                f.name
            ));
        }
        if f.ftype == FieldType::Counter && !f.constraint.as_ref().is_some_and(|c| c.monotonic) {
            return Err(format!("field {}: counter must be monotonic", f.name));
        }
        if f.ftype == FieldType::Counter {
            if let Some(c) = &f.constraint {
                if c.allowed.is_some() || c.min.is_some() || c.max.is_some() {
                    return Err(format!("field {}: counter supports only monotonic", f.name));
                }
            }
        }
        if f.ftype == FieldType::Fixed && f.constraint.is_some() {
            return Err(format!(
                "field {}: fixed fields cannot carry a constraint",
                f.name
            ));
        }
    }
    // Bits are indexed MSB-first, the same order compose uses.
    let mut covered = 0u128;
    for f in &layout.fields {
        let bits = field_bits(f.start, f.length);
        if covered & bits != 0 {
            return Err(format!("overlapping field {}", f.name));
        }
        covered |= bits;
    }
    for f in &layout.fields {
        let bits = field_bits(f.start, f.length);
        for &i in &crate::uuid::FORCED_BITS {
            if bits & (1u128 << (127 - i)) != 0 {
                return Err(format!(
                    "field {} covers forced version/variant bit {}",
                    f.name, i
                ));
            }
        }
    }
    Ok(())
}

/// Fill every bit outside declared fields and the version/variant nibble with generated `rand_*` fields.
pub fn complete_layout(name: &str, mut fields: Vec<V8Field>) -> V8Layout {
    let mut covered = [false; 128];
    for f in &fields {
        for i in 0..f.length {
            if let Some(slot) = f.start.checked_add(i).and_then(|p| covered.get_mut(p)) {
                *slot = true;
            }
        }
    }
    for &i in &crate::uuid::FORCED_BITS {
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

struct ClosureEntropy<F>(F);

impl<F: FnMut(u32) -> u32> Entropy for ClosureEntropy<F> {
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(4) {
            let v = (self.0)(u32::MAX);
            let b = v.to_le_bytes();
            let n = chunk.len();
            chunk.copy_from_slice(&b[..n]);
        }
    }
}

/// Repair violated fields in place with exact bounded draws; returns the repair count.
///
/// Allowed sets draw uniformly from the set; ranges draw uniformly from
/// [min, max] (or the half-open field edge when one bound is absent). Fixed
/// fields are always written. Monotonic fields are advanced by the generator,
/// not here.
pub fn repair_constraints_entropy<E: Entropy + ?Sized>(
    layout: &V8Layout,
    bytes: &mut [u8],
    entropy: &mut E,
) -> usize {
    if bytes.len() < 16 {
        return 0;
    }
    let mut w = u128::from_be_bytes(bytes[..16].try_into().expect("sixteen bytes checked"));
    let mut repairs = 0;
    let mut dirty = false;
    for f in &layout.fields {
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
        let Some(c) = &f.constraint else { continue };
        if c.monotonic || allowed_ok(c, get as u64) {
            continue;
        }
        let next = if let Some(a) = &c.allowed {
            if a.is_empty() {
                continue;
            }
            a[bounded_u64(entropy, a.len() as u64) as usize] as u128
        } else if let (Some(mn), Some(mx)) = (c.min, c.max) {
            mn as u128 + bounded_u128(entropy, mx.saturating_sub(mn) as u128 + 1)
        } else if let Some(mn) = c.min {
            let hi = mask_u64(f.length);
            mn as u128 + bounded_u128(entropy, hi.saturating_sub(mn) as u128 + 1)
        } else if let Some(mx) = c.max {
            bounded_u128(entropy, mx as u128 + 1)
        } else {
            continue;
        };
        w = (w & !(m << s)) | ((next & m) << s);
        repairs += 1;
        dirty = true;
    }
    if dirty {
        bytes[..16].copy_from_slice(&w.to_be_bytes());
    }
    repairs
}

/// Legacy closure-based repair.
///
/// The closure must return a uniform u32 for the given bound; new code should
/// call repair_constraints_entropy, which enforces exactness itself.
pub fn repair_constraints(
    layout: &V8Layout,
    bytes: &mut [u8],
    next_int: impl FnMut(u32) -> u32,
) -> usize {
    let mut entropy = ClosureEntropy(next_int);
    repair_constraints_entropy(layout, bytes, &mut entropy)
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
    field_masks: Vec<u128>,
    covered: u128,
}

impl CompiledLayout {
    /// Validate once (names, ranges, fixed values, occupied-bit overlaps, forced bits) then freeze masks/shifts.
    pub fn new(layout: &V8Layout) -> Result<Self, String> {
        validate_layout(layout)?;
        let field_masks: Vec<u128> = layout
            .fields
            .iter()
            .map(|f| mask_u128(f.length) << shift_u128(f.start, f.length))
            .collect();
        let covered = field_masks.iter().fold(0u128, |acc, &m| acc | m);
        Ok(Self {
            field_masks,
            covered,
        })
    }
}

/// One constrained field with its bit geometry and value rule resolved.
pub(crate) enum RepairOp {
    Fixed {
        mask: u128,
        shift: u32,
        want: u128,
    },
    Allowed {
        mask: u128,
        shift: u32,
        values: Vec<u64>,
        lo: u64,
        hi: u64,
        contiguous: bool,
    },
    Range {
        mask: u128,
        shift: u32,
        lo: u64,
        hi: u64,
    },
}

/// A field whose value comes from state rather than entropy, with geometry resolved.
enum TypedOp {
    TimestampMs {
        mask: u128,
        shift: u32,
    },
    TimestampUs {
        mask: u128,
        shift: u32,
    },
    Fixed {
        mask: u128,
        shift: u32,
        want: u128,
    },
    Counter {
        mask: u128,
        shift: u32,
        index: usize,
    },
}

/// Everything derivable from a layout that the one-shot API would otherwise
/// recompute per ID.
pub(crate) struct LayoutPlan {
    compiled: CompiledLayout,
    counters: Vec<CounterField>,
    repairs: Vec<RepairOp>,
    typed: Vec<TypedOp>,
}

impl LayoutPlan {
    pub(crate) fn build(layout: &V8Layout) -> Result<Self, String> {
        let counters = counter_fields(layout);
        let compiled = CompiledLayout::new(layout)?;
        let typed = typed_ops(layout, &counters);
        Ok(Self {
            compiled,
            counters,
            repairs: repair_ops(layout),
            typed,
        })
    }

    /// Same semantics as repair_constraints_entropy, with masks, shifts and
    /// value rules resolved once per layout.
    fn repair<E: Entropy + ?Sized>(&self, bytes: &mut [u8], entropy: &mut E) -> usize {
        let mut w = u128::from_be_bytes(bytes[..16].try_into().expect("repair needs 16 bytes"));
        let mut repairs = 0usize;
        let mut dirty = false;
        for op in &self.repairs {
            match op {
                RepairOp::Fixed { mask, shift, want } => {
                    if (w >> shift) & mask != *want {
                        w = (w & !(mask << shift)) | (want << shift);
                        repairs += 1;
                        dirty = true;
                    }
                }
                RepairOp::Allowed {
                    mask,
                    shift,
                    values,
                    lo,
                    hi,
                    contiguous,
                } => {
                    let get = (w >> shift) & mask;
                    let in_set = if get < *lo as u128 || get > *hi as u128 {
                        false
                    } else if *contiguous {
                        true
                    } else {
                        values.iter().any(|&v| v as u128 == get)
                    };
                    if in_set {
                        continue;
                    }
                    let pick = bounded_u64(entropy, values.len() as u64);
                    let value = if *contiguous {
                        *lo + pick
                    } else {
                        values[pick as usize]
                    };
                    w = (w & !(mask << shift)) | ((value as u128 & mask) << shift);
                    repairs += 1;
                    dirty = true;
                }
                RepairOp::Range {
                    mask,
                    shift,
                    lo,
                    hi,
                } => {
                    let get = (w >> shift) & mask;
                    if get >= *lo as u128 && get <= *hi as u128 {
                        continue;
                    }
                    let span = hi.saturating_sub(*lo) as u128 + 1;
                    let v = *lo as u128 + bounded_u128(entropy, span);
                    w = (w & !(mask << shift)) | ((v & mask) << shift);
                    repairs += 1;
                    dirty = true;
                }
            }
        }
        if dirty {
            bytes[..16].copy_from_slice(&w.to_be_bytes());
        }
        repairs
    }
}

fn typed_ops(layout: &V8Layout, counters: &[CounterField]) -> Vec<TypedOp> {
    layout
        .fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let shift = shift_u128(f.start, f.length);
            let mask = mask_u128(f.length) << shift;
            match f.ftype {
                FieldType::TimestampMs => Some(TypedOp::TimestampMs { mask, shift }),
                FieldType::TimestampUs => Some(TypedOp::TimestampUs { mask, shift }),
                FieldType::Fixed => Some(TypedOp::Fixed {
                    mask,
                    shift,
                    want: f.value.unwrap_or(0) as u128 & mask,
                }),
                FieldType::Counter => counters
                    .iter()
                    .position(|cf| cf.field == i)
                    .map(|index| TypedOp::Counter { mask, shift, index }),
                _ => None,
            }
        })
        .collect()
}

fn repair_ops(layout: &V8Layout) -> Vec<RepairOp> {
    layout
        .fields
        .iter()
        .filter_map(|f| {
            let mask = mask_u128(f.length);
            let shift = shift_u128(f.start, f.length);
            if f.ftype == FieldType::Fixed {
                return Some(RepairOp::Fixed {
                    mask,
                    shift,
                    want: f.value.unwrap_or(0) as u128 & mask,
                });
            }
            let Some(c) = &f.constraint else {
                return None;
            };
            if c.monotonic {
                return None;
            }
            if let Some(a) = &c.allowed {
                let mut sorted = a.clone();
                sorted.sort_unstable();
                let lo = *sorted.first().unwrap_or(&0);
                let hi = *sorted.last().unwrap_or(&0);
                let contiguous = sorted.windows(2).all(|pair| pair[1] == pair[0] + 1);
                return Some(RepairOp::Allowed {
                    mask,
                    shift,
                    values: a.clone(),
                    lo,
                    hi,
                    contiguous,
                });
            }
            let hi = match (c.min, c.max) {
                (Some(_), Some(mx)) => mx,
                (Some(_), None) => mask_u64(f.length),
                (None, Some(mx)) => {
                    return Some(RepairOp::Range {
                        mask,
                        shift,
                        lo: 0,
                        hi: mx,
                    });
                }
                (None, None) => return None,
            };
            Some(RepairOp::Range {
                mask,
                shift,
                lo: c.min.unwrap_or(0),
                hi,
            })
        })
        .collect()
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Wasm has no fork and every crypto request crosses into the host, so the
    /// buffer persists across calls.
    static OS_ENTROPY: std::cell::RefCell<BufferedEntropy<OsRng>> =
        std::cell::RefCell::new(BufferedEntropy::new(OsRng));
}

fn with_os_entropy<R>(f: impl FnOnce(&mut BufferedEntropy<OsRng>) -> R) -> R {
    #[cfg(target_arch = "wasm32")]
    {
        OS_ENTROPY.with(|cell| f(&mut cell.borrow_mut()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut entropy = BufferedEntropy::new(OsRng);
        f(&mut entropy)
    }
}

thread_local! {
    /// Last few layout plans. The one-shot API is called per ID with the same
    /// layout, so validation, masks, counter fields, and positions are derived
    /// once per layout rather than once per ID.
    static PLAN_CACHE: std::cell::RefCell<Vec<(V8Layout, std::rc::Rc<LayoutPlan>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Reused state buffer: reset to zeros on each borrow so counter semantics
    /// stay identical to a freshly allocated state.
    static STATE_SCRATCH: std::cell::RefCell<Option<GenState>> =
        const { std::cell::RefCell::new(None) };
}

const PLAN_CACHE_LEN: usize = 8;

/// Equality on exactly the layout data that affects a plan. Names are
/// excluded: two layouts that differ only in names produce the same plan.
fn plan_same(a: &V8Layout, b: &V8Layout) -> bool {
    if a.fields.len() != b.fields.len() {
        return false;
    }
    for (x, y) in a.fields.iter().zip(&b.fields) {
        if x.start != y.start || x.length != y.length || x.ftype != y.ftype || x.value != y.value {
            return false;
        }
        match (&x.constraint, &y.constraint) {
            (None, None) => {}
            (Some(p), Some(q)) => {
                if p.min != q.min
                    || p.max != q.max
                    || p.monotonic != q.monotonic
                    || p.allowed != q.allowed
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

pub(crate) fn plan_for(layout: &V8Layout) -> Result<std::rc::Rc<LayoutPlan>, String> {
    PLAN_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some((_, plan)) = cache.iter().find(|(l, _)| plan_same(l, layout)) {
            return Ok(std::rc::Rc::clone(plan));
        }
        let plan = std::rc::Rc::new(LayoutPlan::build(layout)?);
        if cache.len() >= PLAN_CACHE_LEN {
            cache.remove(0);
        }
        cache.push((layout.clone(), std::rc::Rc::clone(&plan)));
        Ok(plan)
    })
}

fn with_scratch_state<R>(tick: u64, n_counters: usize, f: impl FnOnce(&mut GenState) -> R) -> R {
    let mut state = STATE_SCRATCH
        .with(|cell| cell.borrow_mut().take())
        .unwrap_or(GenState {
            tick,
            counters: Vec::new(),
            started: false,
        });
    state.tick = tick;
    state.started = false;
    state.counters.clear();
    state.counters.resize(n_counters, 0);
    let out = f(&mut state);
    STATE_SCRATCH.with(|cell| *cell.borrow_mut() = Some(state));
    out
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
    let mut sel = 0u128;
    for (fi, &m) in compiled.field_masks.iter().enumerate() {
        if ((field_select >> fi) & 1) == 1 {
            sel |= m;
        }
    }
    let child = ((wa & sel) | (wb & !sel)) & compiled.covered;
    let mut out = child.to_be_bytes();
    force_version_variant(&mut out);
    out
}

/// Generate one structured UUID from fresh CSPRNG parents with repair.
pub fn gen_structured_single(layout: &V8Layout) -> String {
    gen_structured_single_at(layout, now_ms())
}

/// Generate one structured UUID with a caller-supplied timestamp (hosts without a clock pass their own time).
pub fn gen_structured_single_at(layout: &V8Layout, now_ms: u64) -> String {
    try_gen_structured_single_at(layout, now_ms).expect("invalid layout")
}

/// Fallible single-ID generation: an invalid layout is an error, never an abort.
pub fn try_gen_structured_single_at(layout: &V8Layout, now_ms: u64) -> Result<String, String> {
    let plan = plan_for(layout)?;
    let child = with_os_entropy(|entropy| {
        with_scratch_state(now_ms, plan.counters.len(), |state| {
            gen_one_planned(&plan, layout, state, entropy)
        })
    });
    Ok(to_uuid_string(&child))
}

/// Generate `n` structured UUIDs; monotonic counters advance across the batch.
pub fn gen_structured_many(layout: &V8Layout, n: usize) -> Vec<String> {
    gen_structured_many_at(layout, n, now_ms())
}

/// Bits covered by an MSB-first field at `start` of width `len`.
#[inline]
fn field_bits(start: usize, len: usize) -> u128 {
    if len >= 128 {
        u128::MAX
    } else {
        ((1u128 << len) - 1) << (128 - start - len)
    }
}

/// Right-shift placing an MSB-first field at `start` of width `len` in a u128 word.
fn shift_u128(start: usize, len: usize) -> u32 {
    (128 - (start + len)) as u32
}

pub(crate) struct CounterField {
    pub(crate) field: usize,
    pub(crate) max: u64,
}

fn counter_fields(layout: &V8Layout) -> Vec<CounterField> {
    layout
        .fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            if f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic) {
                Some(CounterField {
                    field: i,
                    max: mask_u64(f.length),
                })
            } else {
                None
            }
        })
        .collect()
}

struct GenState {
    tick: u64,
    counters: Vec<u64>,
    started: bool,
}

fn init_counters<E: Entropy + ?Sized>(
    state: &mut GenState,
    fields: &[CounterField],
    entropy: &mut E,
) {
    for (k, cf) in fields.iter().enumerate() {
        let half = cf.max / 2 + 1;
        state.counters[k] = bounded_u64(entropy, half);
    }
    state.started = true;
}

fn advance_counters(state: &mut GenState, fields: &[CounterField]) {
    if fields.len() == 1 {
        let max = fields[0].max;
        if state.counters[0] >= max {
            state.tick = state.tick.saturating_add(1);
            state.counters[0] = 0;
        } else {
            state.counters[0] += 1;
        }
        return;
    }
    for k in 0..fields.len() {
        if state.counters[k] >= fields[k].max {
            state.tick = state.tick.saturating_add(1);
            state.counters.fill(0);
            return;
        }
    }
    for k in 0..fields.len() {
        let next = state.counters[k].saturating_add(1);
        state.counters[k] = if next > fields[k].max {
            fields[k].max
        } else {
            next
        };
    }
}

fn apply_typed(mut w: u128, op: &TypedOp, tick: u64, counters: &[u64]) -> u128 {
    let (mask, shift, v) = match *op {
        TypedOp::TimestampMs { mask, shift } => (mask, shift, tick),
        TypedOp::TimestampUs { mask, shift } => (mask, shift, tick.saturating_mul(1000)),
        TypedOp::Fixed { mask, shift, want } => (mask, shift, want as u64),
        TypedOp::Counter { mask, shift, index } => (mask, shift, counters[index]),
    };
    w = (w & !mask) | (((v as u128) << shift) & mask);
    w
}

fn write_typed_fields(bytes: &mut [u8], tick: u64, counters: &[u64], ops: &[TypedOp]) {
    let mut w = u128::from_be_bytes(bytes[..16].try_into().expect("needs 16 bytes"));
    for op in ops {
        w = apply_typed(w, op, tick, counters);
    }
    bytes[..16].copy_from_slice(&w.to_be_bytes());
}

/// Declaration indices of the monotonic counter fields, in layout order.
pub(crate) fn counter_positions(layout: &V8Layout) -> Vec<usize> {
    layout
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic)
        })
        .map(|(i, _)| i)
        .collect()
}

/// One composed ID from explicit counter values.
fn compose_with_counters<E: Entropy + ?Sized>(
    _layout: &V8Layout,
    plan: &LayoutPlan,
    tick: u64,
    counters: &[u64],
    entropy: &mut E,
) -> [u8; 16] {
    let mut a = [0u8; 16];
    let mut b = [0u8; 16];
    let mut sel = [0u8; 8];
    entropy.fill_parts(&mut [&mut a[..], &mut b[..], &mut sel[..]]);
    let mut child = compose_structured_compiled(&plan.compiled, &a, &b, u64::from_le_bytes(sel));
    write_typed_fields(&mut child, tick, counters, &plan.typed);
    plan.repair(&mut child, entropy);
    force_version_variant(&mut child);
    child
}

/// One composed ID from a leased counter vector.
pub(crate) fn compose_one<E: Entropy + ?Sized>(
    layout: &V8Layout,
    plan: &LayoutPlan,
    tick: u64,
    counters: &[u64],
    entropy: &mut E,
) -> [u8; 16] {
    compose_with_counters(layout, plan, tick, counters, entropy)
}

/// One ID using the precompiled repair rules.
fn gen_one_planned<E: Entropy + ?Sized>(
    plan: &LayoutPlan,
    layout: &V8Layout,
    state: &mut GenState,
    entropy: &mut E,
) -> [u8; 16] {
    if !state.started {
        init_counters(state, &plan.counters, entropy);
    }
    advance_counters(state, &plan.counters);
    compose_with_counters(layout, plan, state.tick, &state.counters, entropy)
}

fn gen_many_state<E: Entropy + ?Sized>(
    layout: &V8Layout,
    plan: &LayoutPlan,
    state: &mut GenState,
    n: usize,
    entropy: &mut E,
) -> Vec<String> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let child = gen_one_planned(plan, layout, state, entropy);
        out.push(to_uuid_string(&child));
    }
    out
}

/// Generate `n` structured UUIDs from the OS CSPRNG at a caller-supplied timestamp.
///
/// Counters advance once per emitted ID and stall to the next millisecond on
/// exhaustion instead of wrapping. Use StructuredGenerator for a sequence that
/// stays monotonic across calls.
pub fn gen_structured_many_at(layout: &V8Layout, n: usize, now: u64) -> Vec<String> {
    with_os_entropy(|entropy| gen_structured_many_seeded_at(layout, n, now, entropy))
}

/// Generate `n` structured UUIDs from an explicit entropy source.
pub fn gen_structured_many_seeded_at<E: Entropy + ?Sized>(
    layout: &V8Layout,
    n: usize,
    now: u64,
    entropy: &mut E,
) -> Vec<String> {
    let plan = plan_for(layout).expect("invalid layout");
    let mut state = GenState {
        tick: now,
        counters: vec![0; plan.counters.len()],
        started: false,
    };
    gen_many_state(layout, &plan, &mut state, n, entropy)
}

/// Stateful structured generator.
///
/// The clock never moves backwards, and monotonic counters persist across
/// calls. This is the production API for a stream of keys; the free functions
/// are one-shot helpers.
pub struct StructuredGenerator<E: Entropy> {
    layout: V8Layout,
    plan: LayoutPlan,
    state: GenState,
    entropy: E,
}

impl<E: Entropy> StructuredGenerator<E> {
    /// Build a generator from a validated layout and an entropy source.
    pub fn new(layout: V8Layout, entropy: E) -> Result<Self, String> {
        let plan = LayoutPlan::build(&layout)?;
        let state = GenState {
            tick: 0,
            counters: vec![0; plan.counters.len()],
            started: false,
        };
        Ok(Self {
            layout,
            plan,
            state,
            entropy,
        })
    }

    /// Next ID at the host clock.
    pub fn next_id(&mut self) -> String {
        self.next_at(now_ms())
    }

    /// Next ID at an explicit clock; the generator never moves backwards.
    #[inline]
    pub fn next_at(&mut self, now: u64) -> String {
        let mut out = String::with_capacity(36);
        self.next_at_into(now, &mut out);
        out
    }

    /// Next ID written into a reusable buffer.
    #[inline]
    pub fn next_at_into(&mut self, now: u64, out: &mut String) {
        if now > self.state.tick {
            self.state.tick = now;
        }
        let child = gen_one_planned(&self.plan, &self.layout, &mut self.state, &mut self.entropy);
        crate::uuid::write_uuid_string(&child, out);
    }

    /// Borrow the entropy source (used by byte-accounting harnesses).
    pub fn entropy(&self) -> &E {
        &self.entropy
    }

    /// Mutably borrow the entropy source.
    pub fn entropy_mut(&mut self) -> &mut E {
        &mut self.entropy
    }

    /// Read the declared fields of an ID generated by this layout.
    pub fn read(&self, id: &str) -> Result<std::collections::HashMap<String, u128>, String> {
        read_structured_map(id, &self.layout)
    }
}

/// Parameters for a database-key layout: timestamp, shard, and optional counter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbkeySpec {
    /// Layout name.
    pub name: String,
    /// Timestamp start and width.
    pub timestamp: (usize, usize),
    /// Shard start and width.
    pub shard: (usize, usize),
    /// Shard values.
    pub shard_allowed: Vec<u64>,
    /// Counter start and width; `None` omits the counter.
    pub counter: Option<(usize, usize)>,
}

// ---- entropy-optimal joint structured sampler ----

struct JointOp {
    shifted_mask: u128,
    shift: u32,
    n: u64,
    allowed: Option<Vec<u64>>,
    lo: u64,
}

struct JointPlan {
    joint: Vec<JointOp>,
    product: u128,
    filler_left: Vec<FillerRun>,
    filler_right: Vec<FillerRun>,
    domain: u128,
    counters: Vec<CounterField>,
    typed: Vec<TypedOp>,
}

struct FillerRun {
    source_mask: u128,
    amount: u32,
}

fn filler_runs(mask: u128) -> Vec<(u32, u32)> {
    let mut runs = Vec::new();
    let mut i = 0usize;
    while i < 128 {
        if (mask >> (127 - i)) & 1 == 1 {
            let start = i;
            while i < 128 && (mask >> (127 - i)) & 1 == 1 {
                i += 1;
            }
            runs.push((start as u32, (i - start) as u32));
        } else {
            i += 1;
        }
    }
    runs
}

fn compile_filler_runs(runs: &[(u32, u32)], filler_bits: u32) -> (Vec<FillerRun>, Vec<FillerRun>) {
    let mut remaining = filler_bits;
    let mut left = Vec::new();
    let mut right = Vec::new();
    for &(start, len) in runs {
        remaining -= len;
        let delta = (128 - start - len) as i32 - remaining as i32;
        let run = FillerRun {
            source_mask: ((1u128 << len) - 1) << remaining,
            amount: delta.unsigned_abs(),
        };
        if delta >= 0 {
            left.push(run);
        } else {
            right.push(run);
        }
    }
    (left, right)
}

fn joint_op(f: &V8Field) -> Result<Option<JointOp>, String> {
    let Some(c) = &f.constraint else {
        return Ok(None);
    };
    let (n, allowed, lo) = if let Some(a) = &c.allowed {
        if a.is_empty() {
            return Err("empty allowed set".into());
        }
        (a.len() as u64, Some(a.clone()), 0)
    } else if let (Some(mn), Some(mx)) = (c.min, c.max) {
        let span = mx.checked_sub(mn).ok_or("min > max")?;
        (span.checked_add(1).ok_or("range overflow")?, None, mn)
    } else if let Some(mn) = c.min {
        let hi = mask_u64(f.length);
        (hi.saturating_sub(mn).saturating_add(1), None, mn)
    } else if let Some(mx) = c.max {
        (mx.saturating_add(1), None, 0)
    } else {
        return Ok(None);
    };
    if n == 0 {
        return Err("empty admissible set".into());
    }
    let mask = mask_u128(f.length);
    let shift = shift_u128(f.start, f.length);
    Ok(Some(JointOp {
        shifted_mask: mask << shift,
        shift,
        n,
        allowed,
        lo,
    }))
}

fn write_joint_op(mut w: u128, op: &JointOp, idx: u64) -> u128 {
    let v = match &op.allowed {
        Some(a) => a[idx as usize],
        None => op.lo + idx,
    };
    w = (w & !op.shifted_mask) | (((v as u128) << op.shift) & op.shifted_mask);
    w
}

impl JointPlan {
    fn build(layout: &V8Layout) -> Result<Self, String> {
        validate_layout(layout)?;
        let mut joint = Vec::new();
        let mut constrained_mask = 0u128;
        let mut product: u128 = 1;
        for f in &layout.fields {
            let mask = mask_u128(f.length);
            let shift = shift_u128(f.start, f.length);
            let state = matches!(
                f.ftype,
                FieldType::Fixed
                    | FieldType::TimestampMs
                    | FieldType::TimestampUs
                    | FieldType::Counter
            ) || f.constraint.as_ref().is_some_and(|c| c.monotonic);
            if state {
                constrained_mask |= mask << shift;
                continue;
            }
            let Some(op) = joint_op(f)? else {
                continue;
            };
            product = product
                .checked_mul(op.n as u128)
                .ok_or("joint product exceeds 128 bits")?;
            joint.push(op);
            constrained_mask |= mask << shift;
        }
        let forced = field_bits(48, 4) | field_bits(64, 2);
        let filler_mask = !(constrained_mask | forced);
        let raw_runs = filler_runs(filler_mask);
        let filler_bits: u32 = raw_runs.iter().map(|(_, len)| len).sum();
        let (filler_left, filler_right) = compile_filler_runs(&raw_runs, filler_bits);
        if filler_bits >= 128 {
            return Err("joint domain exceeds 128 bits".into());
        }
        let domain = product
            .checked_mul(1u128 << filler_bits)
            .ok_or("joint domain exceeds 128 bits")?;
        let counters = counter_fields(layout);
        let typed = typed_ops(layout, &counters);
        Ok(Self {
            joint,
            product,
            filler_left,
            filler_right,
            domain,
            counters,
            typed,
        })
    }

    fn write_state_fields(&self, tick: u64, counters: &[u64]) -> u128 {
        let mut w = 0u128;
        for op in &self.typed {
            w = apply_typed(w, op, tick, counters);
        }
        w
    }

    fn write_constrained(&self, mut w: u128, j: u128) -> u128 {
        if self.joint.len() == 1 {
            let op = &self.joint[0];
            let idx = if j < op.n as u128 {
                j as u64
            } else {
                (j % op.n as u128) as u64
            };
            return write_joint_op(w, op, idx);
        }
        if self.product <= u64::MAX as u128 {
            let mut jj = j as u64;
            for op in &self.joint {
                let idx = if jj < op.n {
                    let idx = jj;
                    jj = 0;
                    idx
                } else {
                    let idx = jj % op.n;
                    jj /= op.n;
                    idx
                };
                w = write_joint_op(w, op, idx);
            }
        } else {
            let mut jj = j;
            for op in &self.joint {
                let idx = if jj < op.n as u128 {
                    let idx = jj as u64;
                    jj = 0;
                    idx
                } else {
                    let idx = (jj % op.n as u128) as u64;
                    jj /= op.n as u128;
                    idx
                };
                w = write_joint_op(w, op, idx);
            }
        }
        w
    }

    fn write_filler(&self, mut w: u128, filler: u128) -> u128 {
        for run in &self.filler_left {
            w |= (filler & run.source_mask) << run.amount;
        }
        for run in &self.filler_right {
            w |= (filler & run.source_mask) >> run.amount;
        }
        w
    }

    fn compose_index(&self, tick: u64, counters: &[u64], k: u128) -> [u8; 16] {
        let w = self.write_state_fields(tick, counters);
        let w = self.write_constrained(w, k % self.product);
        let w = self.write_filler(w, k / self.product);
        let mut out = w.to_be_bytes();
        force_version_variant(&mut out);
        out
    }
}

/// Stateful generator whose whole admissible set is drawn jointly.
///
/// One bounded draw selects an index over the product of the constrained fields
/// and the filler space; mixed-radix divmod recovers the constrained values and
/// the remaining bits. The decode is a bijection, so the output is exactly
/// uniform over the admissible set conditional on the fixed clock and counter
/// state. A valid v8 layout has at most 122 variable bits, so the combined domain
/// always fits in 128 bits. The dbkey layout
/// consumes about 6.7 bytes per identifier, multitenant about 13.4, and
/// eventsourcing about 12.3, instead of the 40 or more bytes of the
/// two-parent path.
pub struct JointGenerator<E: Entropy> {
    layout: V8Layout,
    plan: std::rc::Rc<JointPlan>,
    state: GenState,
    reservoir: BitReservoir,
    entropy: E,
}

impl<E: Entropy> JointGenerator<E> {
    /// Build a joint generator from a validated layout and an entropy source.
    pub fn new(layout: V8Layout, entropy: E) -> Result<Self, String> {
        let plan = joint_plan_for(&layout)?;
        let state = GenState {
            tick: 0,
            counters: vec![0; plan.counters.len()],
            started: false,
        };
        Ok(Self {
            layout,
            plan,
            state,
            reservoir: BitReservoir::new(),
            entropy,
        })
    }

    /// The layout this generator was built from.
    pub fn layout(&self) -> &V8Layout {
        &self.layout
    }

    /// Next identifier at the host clock.
    pub fn next_id(&mut self) -> String {
        self.next_at(now_ms())
    }

    /// Borrow the entropy source (used by byte-accounting harnesses).
    pub fn entropy(&self) -> &E {
        &self.entropy
    }

    /// Mutably borrow the entropy source.
    pub fn entropy_mut(&mut self) -> &mut E {
        &mut self.entropy
    }

    pub(crate) fn domain(&self) -> u128 {
        self.plan.domain
    }

    pub(crate) fn prepare_at(&mut self, now: u64) {
        if now > self.state.tick {
            self.state.tick = now;
        }
        if !self.state.started {
            init_counters(&mut self.state, &self.plan.counters, &mut self.entropy);
        }
        advance_counters(&mut self.state, &self.plan.counters);
    }

    pub(crate) fn render_index(&self, k: u128) -> String {
        let mut out = String::with_capacity(36);
        self.render_index_into(k, &mut out);
        out
    }

    #[inline]
    pub(crate) fn render_index_into(&self, k: u128, out: &mut String) {
        let bytes = self
            .plan
            .compose_index(self.state.tick, &self.state.counters, k);
        crate::uuid::write_uuid_string(&bytes, out);
    }

    /// Next identifier at an explicit clock; the clock never moves backwards.
    #[inline]
    pub fn next_at(&mut self, now: u64) -> String {
        let mut out = String::with_capacity(36);
        self.next_at_into(now, &mut out);
        out
    }

    /// Next identifier written into a reusable buffer, avoiding one allocation per ID.
    #[inline]
    pub fn next_at_into(&mut self, now: u64, out: &mut String) {
        self.prepare_at(now);
        let k = if self.plan.domain == 1 {
            0
        } else {
            uniform_below(&mut self.entropy, &mut self.reservoir, self.plan.domain)
        };
        self.render_index_into(k, out);
    }
}

thread_local! {
    static JOINT_PLAN_CACHE: std::cell::RefCell<Vec<(V8Layout, std::rc::Rc<JointPlan>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

const JOINT_PLAN_CACHE_LEN: usize = 4;

fn joint_plan_for(layout: &V8Layout) -> Result<std::rc::Rc<JointPlan>, String> {
    JOINT_PLAN_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some((_, plan)) = cache.iter().find(|(l, _)| plan_same(l, layout)) {
            return Ok(std::rc::Rc::clone(plan));
        }
        let plan = std::rc::Rc::new(JointPlan::build(layout)?);
        if cache.len() >= JOINT_PLAN_CACHE_LEN {
            cache.remove(0);
        }
        cache.push((layout.clone(), std::rc::Rc::clone(&plan)));
        Ok(plan)
    })
}

/// One joint-sampled structured identifier at an explicit timestamp.
pub fn gen_structured_joint_at(layout: &V8Layout, now: u64) -> Result<String, String> {
    let plan = joint_plan_for(layout)?;
    let mut entropy = OsRng;
    let mut state = GenState {
        tick: now,
        counters: vec![0; plan.counters.len()],
        started: false,
    };
    init_counters(&mut state, &plan.counters, &mut entropy);
    advance_counters(&mut state, &plan.counters);
    let mut reservoir = BitReservoir::new();
    let k = if plan.domain == 1 {
        0
    } else {
        uniform_below(&mut entropy, &mut reservoir, plan.domain)
    };
    let out = plan.compose_index(state.tick, &state.counters, k);
    Ok(to_uuid_string(&out))
}
impl Default for DbkeySpec {
    fn default() -> Self {
        Self {
            name: "dbkey".into(),
            timestamp: (0, 48),
            shard: (52, 8),
            shard_allowed: vec![1, 2, 3, 4, 5],
            counter: Some((66, 16)),
        }
    }
}

/// Raw dbkey fields, before gap filling.
pub fn dbkey_fields(spec: &DbkeySpec) -> Vec<V8Field> {
    let mut fields = vec![
        V8Field {
            name: "timestamp".into(),
            start: spec.timestamp.0,
            length: spec.timestamp.1,
            ftype: FieldType::TimestampMs,
            constraint: None,
            value: None,
        },
        V8Field {
            name: "shard".into(),
            start: spec.shard.0,
            length: spec.shard.1,
            ftype: FieldType::Shard,
            constraint: Some(Constraint {
                allowed: Some(spec.shard_allowed.clone()),
                ..Default::default()
            }),
            value: None,
        },
    ];
    if let Some((start, length)) = spec.counter {
        fields.push(V8Field {
            name: "counter".into(),
            start,
            length,
            ftype: FieldType::Counter,
            constraint: Some(Constraint {
                monotonic: true,
                ..Default::default()
            }),
            value: None,
        });
    }
    fields
}

/// Build a complete dbkey layout from explicit geometry.
pub fn dbkey_layout_from(spec: DbkeySpec) -> V8Layout {
    complete_layout(&spec.name, dbkey_fields(&spec))
}
/// Shipped dbkey layout: 48-bit timestamp, 8-bit shard (1-5), 16-bit monotonic counter.
pub fn dbkey_layout() -> V8Layout {
    dbkey_layout_from(DbkeySpec::default())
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
                length: 16,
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
                start: 16,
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
/// True when `uuid` is a v8 UUID that satisfies every declared fixed value and
/// non-monotonic constraint. Monotonic fields are sequence state and are not
/// checked here.
pub fn validate_id(uuid: &str, layout: &V8Layout) -> bool {
    if validate_layout(layout).is_err() {
        return false;
    }
    let Ok(b) = uuid_to_bytes(uuid) else {
        return false;
    };
    if !crate::uuid::is_v8(&b) {
        return false;
    }
    for f in &layout.fields {
        let v = get_field_value(&b, f);
        if f.ftype == FieldType::Fixed && v != f.value.unwrap_or(0) as u128 {
            return false;
        }
        if let Some(c) = &f.constraint {
            if !c.monotonic && !allowed_ok(c, v as u64) {
                return false;
            }
        }
    }
    true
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
    fn general_and_plan_repair_match() {
        for layout in [dbkey_layout(), conformance_layout()] {
            let plan = LayoutPlan::build(&layout).unwrap();
            let base = [0xABu8; 16];
            let mut general = base;
            let mut planned = base;
            let mut e1 = crate::rng::SeededRng::new(11, 22);
            let mut e2 = crate::rng::SeededRng::new(11, 22);
            let r1 = repair_constraints_entropy(&layout, &mut general, &mut e1);
            let r2 = plan.repair(&mut planned, &mut e2);
            assert_eq!(general, planned, "layout {}", layout.name);
            assert_eq!(r1, r2, "layout {}", layout.name);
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
    fn buffered_entropy_reduces_os_requests() {
        struct Counting {
            inner: crate::rng::SeededRng,
            calls: usize,
        }
        impl Entropy for Counting {
            fn fill(&mut self, buf: &mut [u8]) {
                self.calls += 1;
                self.inner.fill(buf);
            }
        }
        let layout = dbkey_layout();
        let n = 32;
        let mut plain = Counting {
            inner: crate::rng::SeededRng::new(7, 9),
            calls: 0,
        };
        let a = gen_structured_many_seeded_at(&layout, n, 1000, &mut plain);
        let mut buffered = BufferedEntropy::new(Counting {
            inner: crate::rng::SeededRng::new(7, 9),
            calls: 0,
        });
        let b = gen_structured_many_seeded_at(&layout, n, 1000, &mut buffered);
        assert_eq!(a, b);
        assert!(
            buffered.inner().calls < plain.calls,
            "buffered {} calls, plain {} calls",
            buffered.inner().calls,
            plain.calls
        );
    }

    #[test]
    #[ignore]
    fn bench_joint_vs_repair() {
        use std::hint::black_box;
        use std::time::Instant;
        let layout = dbkey_layout();
        let n = 200_000usize;
        let mut g = JointGenerator::new(layout.clone(), crate::rng::SeededRng::new(1, 2)).unwrap();
        let t = Instant::now();
        for _ in 0..n {
            black_box(g.next_at(1000));
        }
        println!("joint cached        {:?}", t.elapsed());
        let t = Instant::now();
        let mut e = crate::rng::SeededRng::new(1, 2);
        for _ in 0..n / 100 {
            black_box(gen_structured_many_seeded_at(&layout, 100, 1000, &mut e));
        }
        println!("repair amortized    {:?}", t.elapsed());
    }

    #[test]
    fn no_contiguous_64_bit_mac_can_fit() {
        for start in 0..=64usize {
            let end = start + 64;
            let hits_forced = (start < 52 && end > 48) || (start < 66 && end > 64);
            assert!(
                hits_forced || end > 128,
                "64-bit mac at {start} unexpectedly fits"
            );
        }
    }

    #[test]
    #[ignore]
    fn bench_call_overhead() {
        use std::hint::black_box;
        use std::time::Instant;
        let layout = dbkey_layout();
        let plan = plan_for(&layout).unwrap();
        let n = 1_000_000;
        let t = Instant::now();
        for _ in 0..n {
            black_box(plan_for(&layout).unwrap());
        }
        println!("plan_for            {:?}", t.elapsed());
        let t = Instant::now();
        for i in 0..n {
            let mut e = crate::rng::SeededRng::new(i as u32, 2);
            black_box(with_scratch_state(1000, plan.counters.len(), |st| {
                gen_one_planned(&plan, &layout, st, &mut e)
            }));
        }
        println!("scratch+gen         {:?}", t.elapsed());
        let t = Instant::now();
        for _ in 0..n {
            black_box(to_uuid_string(&[0xABu8; 16]));
        }
        println!("to_uuid_string      {:?}", t.elapsed());
        let t = Instant::now();
        for i in 0..n {
            let mut e = crate::rng::SeededRng::new(i as u32, 2);
            black_box(gen_structured_many_seeded_at(&layout, 1, 1000, &mut e));
        }
        println!("many_seeded n=1     {:?}", t.elapsed());
        let t = Instant::now();
        for i in 0..n {
            let mut e = crate::rng::SeededRng::new(i as u32, 2);
            black_box(gen_structured_many_seeded_at(&layout, 100, 1000, &mut e));
        }
        println!("many_seeded n=100   {:?}", t.elapsed());
    }

    #[test]
    fn single_at_matches_shape() {
        let layout = multitenant_layout();
        let b = uuid_to_bytes(&gen_structured_single_at(&layout, 42)).unwrap();
        assert_eq!(b[6] >> 4, 0x8);
        assert_eq!(b[8] >> 6, 0b10);
    }
}
