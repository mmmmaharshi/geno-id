//! Content-addressed layout registry and read-compatibility migration planner.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use crate::structured::{validate_layout, Constraint, FieldType, V8Field, V8Layout};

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

fn type_tag(t: &FieldType) -> u8 {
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

/// In-memory registry keyed by content-addressed layout ID.
///
/// Registering a second, different layout under an existing name is an error.
/// Registering the same layout twice is idempotent. This removes the
/// name-keyed state footgun: two structurally different layouts cannot share
/// a registry entry by accident.
#[derive(Default)]
pub struct LayoutRegistry {
    layouts: BTreeMap<[u8; 16], V8Layout>,
    names: BTreeMap<String, [u8; 16]>,
}

impl LayoutRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Validate, fingerprint, and register a layout; returns its ID.
    pub fn register(&mut self, layout: V8Layout) -> Result<[u8; 16], String> {
        validate_layout(&layout)?;
        let id = layout_id(&layout);
        if let Some(existing) = self.names.get(&layout.name) {
            if *existing != id {
                return Err(format!(
                    "layout name {} already registered with a different fingerprint",
                    layout.name
                ));
            }
            return Ok(id);
        }
        self.names.insert(layout.name.clone(), id);
        self.layouts.entry(id).or_insert(layout);
        Ok(id)
    }

    /// Layout by content ID.
    pub fn get_by_id(&self, id: &[u8; 16]) -> Option<&V8Layout> {
        self.layouts.get(id)
    }

    /// Layout by registered name.
    pub fn get_by_name(&self, name: &str) -> Option<&V8Layout> {
        self.names.get(name).and_then(|id| self.layouts.get(id))
    }

    /// Content ID registered under a name.
    pub fn id_of(&self, name: &str) -> Option<[u8; 16]> {
        self.names.get(name).copied()
    }

    /// Number of distinct content IDs.
    pub fn len(&self) -> usize {
        self.layouts.len()
    }

    /// True when no layouts are registered.
    pub fn is_empty(&self) -> bool {
        self.layouts.is_empty()
    }
}

/// Read-compatibility verdict for a layout pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationStatus {
    /// Same content fingerprint.
    Identical,
    /// Every old ID is readable under the new declaration; removed fields are ignored.
    ReadCompatible,
    /// At least one new field has no source, or a constraint narrowed.
    Incompatible,
}

/// One old-name to new-name field mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldMap {
    /// Field name in the old layout.
    pub from: String,
    /// Field name in the new layout.
    pub to: String,
}

/// Result of comparing an old and a new layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationPlan {
    /// Compatibility verdict.
    pub status: MigrationStatus,
    /// Field renames and same-name mappings.
    pub field_map: Vec<FieldMap>,
    /// Human-readable reason.
    pub reason: String,
}

fn same_geometry(a: &V8Field, b: &V8Field) -> bool {
    a.start == b.start && a.length == b.length && a.ftype == b.ftype
}

fn constraint_subsumes(to: Option<&Constraint>, from: Option<&Constraint>) -> bool {
    let Some(to) = to else {
        return true;
    };
    let Some(from) = from else {
        return to.allowed.is_none() && to.min.is_none() && to.max.is_none();
    };
    if let Some(ta) = &to.allowed {
        let Some(fa) = &from.allowed else {
            return false;
        };
        return fa.iter().all(|&v| {
            ta.contains(&v) && to.min.is_none_or(|mn| v >= mn) && to.max.is_none_or(|mx| v <= mx)
        });
    }
    if let Some(fa) = &from.allowed {
        return fa
            .iter()
            .all(|&v| to.min.is_none_or(|mn| v >= mn) && to.max.is_none_or(|mx| v <= mx));
    }
    if let Some(tmin) = to.min {
        if from.min.is_none_or(|fmin| fmin < tmin) {
            return false;
        }
    }
    if let Some(tmax) = to.max {
        if from.max.is_none_or(|fmax| fmax > tmax) {
            return false;
        }
    }
    true
}

fn incompatible(reason: String) -> MigrationPlan {
    MigrationPlan {
        status: MigrationStatus::Incompatible,
        field_map: Vec::new(),
        reason,
    }
}

/// Compare an old layout with a new one for read compatibility.
///
/// This is a read/mapping plan, not a key rewrite: an embedded field whose
/// offset changes is incompatible because the old bits are in the wrong place.
/// Removed fields are ignored. A new field must have an old source with the
/// same offset, width, and type, and the new constraint must accept every
/// value the old constraint admitted.
pub fn plan_migration(from: &V8Layout, to: &V8Layout) -> MigrationPlan {
    if let Err(e) = validate_layout(from) {
        return incompatible(format!("old layout is invalid: {e}"));
    }
    if let Err(e) = validate_layout(to) {
        return incompatible(format!("new layout is invalid: {e}"));
    }
    if layout_id(from) == layout_id(to) {
        return MigrationPlan {
            status: MigrationStatus::Identical,
            field_map: Vec::new(),
            reason: "identical layout fingerprint".into(),
        };
    }
    let mut used = vec![false; from.fields.len()];
    let mut field_map = Vec::with_capacity(to.fields.len());
    for tf in &to.fields {
        let mut found = None;
        for (i, ff) in from.fields.iter().enumerate() {
            if !used[i] && ff.name == tf.name && same_geometry(ff, tf) {
                found = Some(i);
                break;
            }
        }
        if found.is_none() {
            for (i, ff) in from.fields.iter().enumerate() {
                if !used[i] && same_geometry(ff, tf) {
                    found = Some(i);
                    break;
                }
            }
        }
        let Some(i) = found else {
            return incompatible(format!(
                "field {} has no source with the same offset, width, and type",
                tf.name
            ));
        };
        let ff = &from.fields[i];
        if tf.ftype == FieldType::Fixed && ff.value != tf.value {
            return incompatible(format!("field {} changes its fixed value", tf.name));
        }
        if !constraint_subsumes(tf.constraint.as_ref(), ff.constraint.as_ref()) {
            return incompatible(format!("field {} narrows the old constraint", tf.name));
        }
        used[i] = true;
        field_map.push(FieldMap {
            from: ff.name.clone(),
            to: tf.name.clone(),
        });
    }
    MigrationPlan {
        status: MigrationStatus::ReadCompatible,
        reason: format!(
            "{} fields mapped; {} old fields ignored",
            field_map.len(),
            from.fields.len() - field_map.len()
        ),
        field_map,
    }
}
