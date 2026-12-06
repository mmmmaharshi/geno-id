//! Content-addressed layout registry and read-compatibility migration planner.

use std::collections::BTreeMap;
use std::sync::Mutex;

use sha2::{Digest, Sha256};

use crate::dist::DurableStore;
use crate::secure::hmac_sha256;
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

// ---------------------------------------------------------------------------
// Signed persistent registry
// ---------------------------------------------------------------------------

const REGISTRY_MAGIC: &[u8; 16] = b"GENOID-REG-v1\0\0\0";
const REGISTRY_VERSION: u32 = 1;

fn w_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn w_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn w_str(out: &mut Vec<u8>, s: &str) {
    w_u32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

fn w_constraint(out: &mut Vec<u8>, c: Option<&Constraint>) {
    let Some(c) = c else {
        out.push(0);
        return;
    };
    out.push(1);
    match &c.allowed {
        None => out.push(0),
        Some(a) => {
            out.push(1);
            w_u32(out, a.len() as u32);
            for &v in a {
                w_u64(out, v);
            }
        }
    }
    match c.min {
        None => out.push(0),
        Some(v) => {
            out.push(1);
            w_u64(out, v);
        }
    }
    match c.max {
        None => out.push(0),
        Some(v) => {
            out.push(1);
            w_u64(out, v);
        }
    }
    out.push(c.monotonic as u8);
}

fn type_from_tag(tag: u8) -> Result<FieldType, String> {
    Ok(match tag {
        1 => FieldType::TimestampMs,
        2 => FieldType::TimestampUs,
        3 => FieldType::Counter,
        4 => FieldType::Shard,
        5 => FieldType::Node,
        6 => FieldType::Process,
        7 => FieldType::Fixed,
        8 => FieldType::Random,
        9 => FieldType::Mac,
        10 => FieldType::Encrypted,
        _ => return Err(format!("unknown field type tag {tag}")),
    })
}

pub(crate) fn encode_layout(layout: &V8Layout) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    w_str(&mut out, &layout.name);
    w_u32(&mut out, layout.fields.len() as u32);
    for f in &layout.fields {
        w_str(&mut out, &f.name);
        w_u32(&mut out, f.start as u32);
        w_u32(&mut out, f.length as u32);
        out.push(type_tag(&f.ftype));
        w_constraint(&mut out, f.constraint.as_ref());
        match f.value {
            None => out.push(0),
            Some(v) => {
                out.push(1);
                w_u64(&mut out, v);
            }
        }
    }
    out
}

struct BytesCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> BytesCursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "registry state overflow".to_string())?;
        if end > self.bytes.len() {
            return Err("truncated registry state".into());
        }
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_be_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }
    fn string(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        String::from_utf8(self.take(len)?.to_vec()).map_err(|_| "bad string encoding".to_string())
    }
    fn done(&self) -> bool {
        self.pos == self.bytes.len()
    }
    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }
}

fn decode_constraint(c: &mut BytesCursor<'_>) -> Result<Option<Constraint>, String> {
    match c.u8()? {
        0 => Ok(None),
        1 => {
            let allowed = match c.u8()? {
                0 => None,
                1 => {
                    let n = c.u32()? as usize;
                    if n > c.remaining() / 8 {
                        return Err("allowed count exceeds remaining registry bytes".into());
                    }
                    let mut values = Vec::with_capacity(n);
                    for _ in 0..n {
                        values.push(c.u64()?);
                    }
                    Some(values)
                }
                other => return Err(format!("bad allowed flag {other}")),
            };
            let min = match c.u8()? {
                0 => None,
                1 => Some(c.u64()?),
                other => return Err(format!("bad min flag {other}")),
            };
            let max = match c.u8()? {
                0 => None,
                1 => Some(c.u64()?),
                other => return Err(format!("bad max flag {other}")),
            };
            let monotonic = match c.u8()? {
                0 => false,
                1 => true,
                other => return Err(format!("bad monotonic flag {other}")),
            };
            Ok(Some(Constraint {
                allowed,
                min,
                max,
                monotonic,
            }))
        }
        other => Err(format!("bad constraint flag {other}")),
    }
}

pub(crate) fn decode_layout(bytes: &[u8]) -> Result<V8Layout, String> {
    let mut c = BytesCursor { bytes, pos: 0 };
    let name = c.string()?;
    let count = c.u32()? as usize;
    if count > 64 {
        return Err("registry layout has too many fields".into());
    }
    let mut fields = Vec::with_capacity(count);
    for _ in 0..count {
        let field_name = c.string()?;
        let start = c.u32()? as usize;
        let length = c.u32()? as usize;
        let ftype = type_from_tag(c.u8()?)?;
        let constraint = decode_constraint(&mut c)?;
        let value = match c.u8()? {
            0 => None,
            1 => Some(c.u64()?),
            other => return Err(format!("bad value flag {other}")),
        };
        fields.push(V8Field {
            name: field_name,
            start,
            length,
            ftype,
            constraint,
            value,
        });
    }
    if !c.done() {
        return Err("trailing layout bytes".into());
    }
    Ok(V8Layout { name, fields })
}

pub(crate) fn signature_message(id: &[u8; 16], encoded: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(19 + 16 + encoded.len());
    data.extend_from_slice(b"genoid-registry-v1\0");
    data.extend_from_slice(id);
    data.extend_from_slice(encoded);
    data
}

pub(crate) fn sign_encoded(id: &[u8; 16], encoded: &[u8], key: &[u8; 32]) -> [u8; 32] {
    hmac_sha256(key, &signature_message(id, encoded))
}

pub(crate) fn signature_valid(
    id: &[u8; 16],
    encoded: &[u8],
    key: &[u8; 32],
    signature: &[u8; 32],
) -> bool {
    &sign_encoded(id, encoded, key) == signature
}

/// HMAC signature over a layout declaration.
pub fn layout_signature(layout: &V8Layout, key: &[u8; 32]) -> [u8; 32] {
    sign_encoded(&layout_id(layout), &encode_layout(layout), key)
}

/// True when the signature matches the layout under this key.
pub fn verify_layout_signature(layout: &V8Layout, key: &[u8; 32], signature: &[u8; 32]) -> bool {
    signature_valid(&layout_id(layout), &encode_layout(layout), key, signature)
}

#[derive(Debug, Clone)]
struct StoredLayout {
    layout: V8Layout,
    signature: [u8; 32],
}

#[derive(Debug, Clone, Default)]
struct RegistryState {
    layouts: BTreeMap<[u8; 16], StoredLayout>,
    names: BTreeMap<String, [u8; 16]>,
}

fn encode_registry(state: &RegistryState) -> Vec<u8> {
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(REGISTRY_MAGIC);
    w_u32(&mut out, REGISTRY_VERSION);
    w_u32(&mut out, state.layouts.len() as u32);
    for (id, stored) in &state.layouts {
        out.extend_from_slice(id);
        out.extend_from_slice(&stored.signature);
        let encoded = encode_layout(&stored.layout);
        w_u32(&mut out, encoded.len() as u32);
        out.extend_from_slice(&encoded);
    }
    out
}

fn decode_registry(bytes: &[u8], key: &[u8; 32]) -> Result<RegistryState, String> {
    let mut c = BytesCursor { bytes, pos: 0 };
    if c.take(REGISTRY_MAGIC.len())? != REGISTRY_MAGIC.as_slice() {
        return Err("bad registry magic".into());
    }
    if c.u32()? != REGISTRY_VERSION {
        return Err("bad registry version".into());
    }
    let count = c.u32()? as usize;
    let mut state = RegistryState::default();
    for _ in 0..count {
        let id: [u8; 16] = c.take(16)?.try_into().expect("16 bytes");
        let signature: [u8; 32] = c.take(32)?.try_into().expect("32 bytes");
        let len = c.u32()? as usize;
        let encoded = c.take(len)?;
        let layout = decode_layout(encoded)?;
        validate_layout(&layout)?;
        if layout_id(&layout) != id {
            return Err("registry layout fingerprint mismatch".into());
        }
        if sign_encoded(&id, encoded, key) != signature {
            return Err("registry signature mismatch".into());
        }
        if state.layouts.contains_key(&id) {
            return Err("duplicate registry layout id".into());
        }
        if state.names.contains_key(&layout.name) {
            return Err(format!("duplicate registry layout name {}", layout.name));
        }
        state.names.insert(layout.name.clone(), id);
        state.layouts.insert(id, StoredLayout { layout, signature });
    }
    if !c.done() {
        return Err("trailing registry bytes".into());
    }
    Ok(state)
}

/// Signed layout registry persisted through a DurableStore.
///
/// Records are verified on load: layout fingerprints, declaration validity,
/// and HMAC signatures must all match. Any tampered byte — declaration,
/// signature, or framing — is a load error, never a silent repair.
pub struct PersistentLayoutRegistry<S: DurableStore> {
    store: S,
    key: [u8; 32],
    state: Mutex<RegistryState>,
}

impl<S: DurableStore> PersistentLayoutRegistry<S> {
    /// Load (or start empty) and verify the persisted registry.
    pub fn new(store: S, key: [u8; 32]) -> Result<Self, String> {
        let state = match store.load().map_err(|e| e.to_string())? {
            Some(bytes) => decode_registry(&bytes, &key)?,
            None => RegistryState::default(),
        };
        Ok(Self {
            store,
            key,
            state: Mutex::new(state),
        })
    }

    /// Validate, sign, persist, and register a layout. Idempotent for the
    /// same declaration; a different declaration under an existing name is
    /// an error and leaves the persisted state untouched.
    pub fn register(&self, layout: V8Layout) -> Result<[u8; 16], String> {
        validate_layout(&layout)?;
        let id = layout_id(&layout);
        let signature = layout_signature(&layout, &self.key);
        let mut guard = self.state.lock().expect("registry lock");
        if let Some(existing) = guard.names.get(&layout.name) {
            if *existing != id {
                return Err(format!(
                    "layout name {} already registered with a different fingerprint",
                    layout.name
                ));
            }
            return Ok(id);
        }
        let mut candidate = guard.clone();
        candidate.names.insert(layout.name.clone(), id);
        candidate
            .layouts
            .insert(id, StoredLayout { layout, signature });
        self.store
            .save(&encode_registry(&candidate))
            .map_err(|e| e.to_string())?;
        *guard = candidate;
        Ok(id)
    }

    /// Signature recorded for a layout ID.
    pub fn signature_of(&self, id: &[u8; 16]) -> Option<[u8; 32]> {
        self.state
            .lock()
            .expect("registry lock")
            .layouts
            .get(id)
            .map(|s| s.signature)
    }

    /// Recompute every signature and fingerprint in memory.
    pub fn verify_all(&self) -> Result<(), String> {
        let guard = self.state.lock().expect("registry lock");
        for (id, stored) in &guard.layouts {
            if layout_id(&stored.layout) != *id {
                return Err("registry fingerprint mismatch".into());
            }
            if !verify_layout_signature(&stored.layout, &self.key, &stored.signature) {
                return Err("registry signature mismatch".into());
            }
        }
        Ok(())
    }

    /// Layout by content ID.
    pub fn get_by_id(&self, id: &[u8; 16]) -> Option<V8Layout> {
        self.state
            .lock()
            .expect("registry lock")
            .layouts
            .get(id)
            .map(|s| s.layout.clone())
    }

    /// Layout by registered name.
    pub fn get_by_name(&self, name: &str) -> Option<V8Layout> {
        let guard = self.state.lock().expect("registry lock");
        let id = guard.names.get(name)?;
        guard.layouts.get(id).map(|s| s.layout.clone())
    }

    /// Content ID registered under a name.
    pub fn id_of(&self, name: &str) -> Option<[u8; 16]> {
        self.state
            .lock()
            .expect("registry lock")
            .names
            .get(name)
            .copied()
    }

    /// Number of distinct content IDs.
    pub fn len(&self) -> usize {
        self.state.lock().expect("registry lock").layouts.len()
    }

    /// True when no layouts are registered.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod codec_tests {
    use super::*;
    use crate::structured::{
        conformance_layout, dbkey_layout, eventsourcing_layout, multitenant_layout,
    };

    #[test]
    fn layout_codec_roundtrips_shipped_layouts() {
        for layout in [
            dbkey_layout(),
            multitenant_layout(),
            eventsourcing_layout(),
            conformance_layout(),
        ] {
            let encoded = encode_layout(&layout);
            assert_eq!(decode_layout(&encoded), Ok(layout));
        }
    }

    #[test]
    fn layout_codec_rejects_every_truncation() {
        let encoded = encode_layout(&dbkey_layout());
        for cut in 0..encoded.len() {
            assert!(decode_layout(&encoded[..cut]).is_err(), "cut {cut}");
        }
    }

    #[test]
    fn layout_codec_rejects_every_single_byte_tamper() {
        let layout = dbkey_layout();
        let encoded = encode_layout(&layout);
        for i in 0..encoded.len() {
            let mut tampered = encoded.clone();
            tampered[i] ^= 0xFF;
            match decode_layout(&tampered) {
                Ok(decoded) => assert_ne!(decoded, layout, "byte {i}"),
                Err(_) => {}
            }
        }
    }
}
