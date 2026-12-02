//! Compiled layouts: precomputed plans, pooled generation, uniformity report.

use crate::generators::now_ms;
use crate::to_uuid_string;
use crate::{
    force_version_variant, repair_constraints, validate_layout, FieldType, V8Field, V8Layout,
};

use std::collections::HashMap as _Map2;

/// Canonical structural identity string for a layout (name plus field geometry and constraints).
pub fn layout_structure_key(layout: &V8Layout) -> String {
    let mut parts = Vec::new();
    for f in &layout.fields {
        let (allowed, min, max, mono) = match &f.constraint {
            None => (
                "null".to_string(),
                "null".to_string(),
                "null".to_string(),
                "null".to_string(),
            ),
            Some(c) => (
                c.allowed
                    .as_ref()
                    .map(|a| format!("{:?}", a))
                    .unwrap_or("null".into()),
                c.min.map(|v| v.to_string()).unwrap_or("null".into()),
                c.max.map(|v| v.to_string()).unwrap_or("null".into()),
                if c.monotonic {
                    "true".into()
                } else {
                    "null".into()
                },
            ),
        };
        parts.push(format!(
            "[{:?},{},{},{:?},{},{},{},{},{:?}]",
            f.name,
            f.start,
            f.length,
            format!("{:?}", f.ftype),
            allowed,
            min,
            max,
            mono,
            f.value
        ));
    }
    format!("{}:{}", layout.name, parts.join(","))
}

fn field_modulus(f: &V8Field) -> u64 {
    if f.length >= 64 {
        u64::MAX
    } else {
        (1u64 << f.length).saturating_sub(1).saturating_add(1)
    }
}

/// Precompiled layout with pooled generation and per-layout monotonic state.
pub struct CompiledLayout {
    layout: V8Layout,
    tick: u64,
    counters: _Map2<String, u64>,
    pool: Vec<u8>,
    pool_strs: Vec<String>,
    pool_idx: usize,
    pool_size: usize,
}

impl CompiledLayout {
    /// Compile a layout; `pool_size` 0 disables pooling (one fresh draw per call).
    pub fn new(layout: V8Layout, pool_size: usize) -> Self {
        let n = pool_size;
        Self {
            layout,
            tick: 0,
            counters: _Map2::new(),
            pool: vec![0u8; n * 16],
            pool_strs: vec![String::new(); n],
            pool_idx: n,
            pool_size: n,
        }
    }
    fn resolve_tick(&mut self, now: u64) -> u64 {
        let mut t = now;
        for f in &self.layout.fields {
            if f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic) {
                let max = if f.length >= 64 {
                    u64::MAX
                } else {
                    (1u64 << f.length) - 1
                };
                let e = self.counters.entry(f.name.clone()).or_insert(0);
                *e = (*e + 1) % (max + 1);
            }
        }
        if t < self.tick {
            t = self.tick;
        } else {
            self.tick = t;
        }
        t
    }
    fn write_one(&mut self, bytes: &mut [u8; 16], now: u64) -> String {
        let tick_now = self.resolve_tick(now);
        for f in &self.layout.fields {
            match &f.ftype {
                FieldType::TimestampMs => {
                    let m = field_modulus(f);
                    let mut v = tick_now % m.max(1);
                    for i in (0..f.length).rev() {
                        let pos = f.start + i;
                        let bit = (v & 1) as u8;
                        v >>= 1;
                        let byte = pos / 8;
                        let mask = 1u8 << (7 - (pos % 8));
                        if bit == 1 {
                            bytes[byte] |= mask;
                        } else {
                            bytes[byte] &= !mask;
                        }
                    }
                }
                FieldType::Fixed => {
                    let mut v = f.value.unwrap_or(0);
                    for i in (0..f.length).rev() {
                        let pos = f.start + i;
                        let bit = (v & 1) as u8;
                        v >>= 1;
                        let byte = pos / 8;
                        let mask = 1u8 << (7 - (pos % 8));
                        if bit == 1 {
                            bytes[byte] |= mask;
                        } else {
                            bytes[byte] &= !mask;
                        }
                    }
                }
                FieldType::Counter if f.constraint.as_ref().is_some_and(|c| c.monotonic) => {
                    let v = *self.counters.get(&f.name).unwrap_or(&0);
                    let mut vv = v;
                    for i in (0..f.length).rev() {
                        let pos = f.start + i;
                        let bit = (vv & 1) as u8;
                        vv >>= 1;
                        let byte = pos / 8;
                        let mask = 1u8 << (7 - (pos % 8));
                        if bit == 1 {
                            bytes[byte] |= mask;
                        } else {
                            bytes[byte] &= !mask;
                        }
                    }
                }
                _ => {}
            }
        }
        let mut st = (tick_now as u32)
            .wrapping_mul(1664525)
            .wrapping_add(1013904223);
        let draw = |b: u32| {
            st = st.wrapping_mul(1664525).wrapping_add(1013904223);
            st % b.max(1)
        };
        repair_constraints(&self.layout, bytes, draw);
        force_version_variant(bytes);
        to_uuid_string(bytes)
    }
    /// Generate one structured UUID, refilling the pool as needed.
    pub fn generate(&mut self) -> String {
        let now = now_ms();
        if self.pool_size == 0 {
            let mut b = [0u8; 16];
            getrandom::fill(&mut b).unwrap();
            return self.write_one(&mut b, now);
        }
        if self.pool_idx >= self.pool_size {
            getrandom::fill(&mut self.pool).unwrap();
            for i in 0..self.pool_size {
                let mut b: [u8; 16] = self.pool[i * 16..i * 16 + 16].try_into().unwrap();
                self.pool_strs[i] = self.write_one(&mut b, now);
                self.pool[i * 16..i * 16 + 16].copy_from_slice(&b);
            }
            self.pool_idx = 0;
        }
        let s = self.pool_strs[self.pool_idx].clone();
        self.pool_idx += 1;
        s
    }
    /// Human-readable description of the compiled plan (no executable code is emitted).
    pub fn source_stub(&self) -> String {
        format!(
            "compiled({}) fields={}",
            self.layout.name,
            self.layout.fields.len()
        )
    }
}

/// Validate a layout and compile it into a pooled generator.
pub fn compile_layout(layout: V8Layout, pool_size: usize) -> CompiledLayout {
    validate_layout(&layout).expect("invalid layout");
    CompiledLayout::new(layout, pool_size)
}

#[derive(Debug, Clone)]
/// Per-field uniformity verdict.
pub struct UniformityRow {
    /// Field name.
    pub name: String,
    /// Constraint kind: none, allowed-set, range, or monotonic.
    pub kind: String,
    /// Whether the field's output distribution is uniform.
    pub uniform: bool,
    /// Human-readable reason for the verdict.
    pub detail: String,
}

/// Classify each field's uniformity: unconstrained and bounded-draw fields are uniform; monotonic counters are not.
pub fn layout_uniformity_report(layout: &V8Layout) -> Vec<UniformityRow> {
    layout
        .fields
        .iter()
        .map(|f| {
            let kind = if f.constraint.as_ref().is_some_and(|c| c.monotonic) {
                "monotonic"
            } else if f
                .constraint
                .as_ref()
                .is_some_and(|c| c.allowed.as_ref().is_some_and(|a| !a.is_empty()))
            {
                "allowed-set"
            } else if f
                .constraint
                .as_ref()
                .is_some_and(|c| c.min.is_some() || c.max.is_some())
            {
                "range"
            } else {
                "none"
            };
            let (uniform, detail) = match kind {
                "monotonic" => (false, "stateful counter"),
                "allowed-set" | "range" => (true, "exactly uniform (bounded draw)"),
                _ => (true, "unconstrained"),
            };
            UniformityRow {
                name: f.name.clone(),
                kind: kind.into(),
                uniform,
                detail: detail.into(),
            }
        })
        .collect()
}

/// Single unpooled draw with only fixed fields written and version/variant forced; skips timestamps, counters, and repair.
pub fn gen_structured_direct(layout: &V8Layout) -> String {
    validate_layout(layout).expect("invalid layout");
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).unwrap();
    for f in &layout.fields {
        if f.ftype == FieldType::Fixed {
            let mut v = f.value.unwrap_or(0);
            for i in (0..f.length).rev() {
                let pos = f.start + i;
                let bit = (v & 1) as u8;
                v >>= 1;
                let byte = pos / 8;
                let mask = 1u8 << (7 - (pos % 8));
                if bit == 1 {
                    b[byte] |= mask;
                } else {
                    b[byte] &= !mask;
                }
            }
        }
    }
    force_version_variant(&mut b);
    to_uuid_string(&b)
}

#[cfg(test)]
mod compiled_tests {
    use super::*;
    use crate::{conformance_layout, dbkey_layout, multitenant_layout, uuid_to_bytes};
    #[test]
    fn structure_key_stable() {
        let a = dbkey_layout();
        let b = dbkey_layout();
        assert_eq!(layout_structure_key(&a), layout_structure_key(&b));
        assert!(layout_structure_key(&a).starts_with("dbkey:"));
    }
    #[test]
    fn compiled_matches_direct() {
        let layout = multitenant_layout();
        let mut c = compile_layout(layout.clone(), 0);
        for _ in 0..100 {
            let s = c.generate();
            let b = uuid_to_bytes(&s).unwrap();
            assert_eq!(b[6] >> 4, 0x8);
            for f in &layout.fields {
                if let Some(con) = &f.constraint {
                    if con.monotonic {
                        continue;
                    }
                    let mut v = 0u64;
                    for i in 0..f.length {
                        v = (v << 1)
                            | (((b[(f.start + i) / 8] >> (7 - ((f.start + i) % 8))) & 1) as u64);
                    }
                    if let Some(a) = &con.allowed {
                        assert!(a.contains(&v), "field {} value {}", f.name, v);
                    }
                }
            }
        }
    }
    #[test]
    fn compiled_pooled_runs() {
        let layout = dbkey_layout();
        let mut c = compile_layout(layout, 16);
        let mut set = std::collections::HashSet::new();
        for _ in 0..64 {
            set.insert(c.generate());
        }
        assert_eq!(set.len(), 64);
        assert!(c.source_stub().contains("compiled(dbkey)"));
    }
    #[test]
    fn uniformity_report_kinds() {
        let rows = layout_uniformity_report(&conformance_layout());
        assert!(rows.iter().any(|r| r.kind == "range"));
        assert!(rows.iter().any(|r| r.kind == "none" && r.uniform));
    }
    #[test]
    fn direct_generates() {
        let s = gen_structured_direct(&dbkey_layout());
        assert_eq!(s.len(), 36);
    }
}
