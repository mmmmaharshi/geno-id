//! Relational constraints over the shipped v8 layout.
//!
//! A [`RelationalLayout`] wraps a [`V8Layout`] with one or more
//! cross-field allowed relations. Generation draws one exact index over the
//! combined domain of the remaining base fields, the filler, and the relation
//! graph, then unranks the relation fields. The existing keyed [`crate::seal`]
//! and [`crate::verify`] cover the resulting identifier, so a relation field
//! cannot be changed without breaking the integrity tag.

use std::collections::HashSet;

use crate::bitstream::{uniform_below, BitReservoir};
use crate::relational_graph::RelationGraph;
use crate::rng::{Entropy, OsRng};
use crate::secure::{seal_with_context, verify_with_context};
use crate::structured::{
    read_field_u64, validate_layout, FieldType, JointGenerator, V8Field, V8Layout,
};
use crate::{to_uuid_string, uuid_to_bytes};

/// One allowed relation across named fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct V8Relation {
    /// Relation name, unique within the layout.
    pub name: String,
    /// Field names; the tuple order follows this list.
    pub fields: Vec<String>,
    /// Allowed tuples; each tuple has one value per field, in order.
    pub allowed: Vec<Vec<u64>>,
}

/// A layout with cross-field relations over a base [`V8Layout`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationalLayout {
    /// The field layout, repaired per field as before.
    pub base: V8Layout,
    /// Cross-field allowed relations.
    pub relations: Vec<V8Relation>,
}

fn field_max(f: &V8Field) -> u64 {
    if f.length >= 64 {
        u64::MAX
    } else {
        (1u64 << f.length) - 1
    }
}

fn relation_kind_ok(t: FieldType) -> bool {
    matches!(
        t,
        FieldType::Shard | FieldType::Node | FieldType::Process | FieldType::Random
    )
}

impl RelationalLayout {
    /// Build and validate a relational layout.
    pub fn new(base: V8Layout, relations: Vec<V8Relation>) -> Result<Self, String> {
        let layout = Self { base, relations };
        layout.validate()?;
        Ok(layout)
    }

    /// Exact number of joint relation tuples for the declared relation set.
    ///
    /// Disjoint relations multiply their tuple counts; overlapping relations use
    /// the exact recursive-conditioning count. The result is the `P` term in the
    /// capacity formula; free-field and residual factors are not included.
    pub fn relation_count(&self) -> Result<u128, String> {
        self.validate()?;
        if fields_are_disjoint(&self.relations) {
            let mut total = 1u128;
            for r in &self.relations {
                total = total
                    .checked_mul(r.allowed.len() as u128)
                    .ok_or_else(|| "relation count exceeds u128".to_string())?;
            }
            return Ok(total);
        }
        Ok(RelationGraph::build(&self.base, &self.relations)?.total())
    }

    /// Induced width of the min-fill elimination order.
    ///
    /// Disjoint relations use the largest relation arity minus one; overlapping
    /// relations use the exact min-fill frontier width.
    pub fn induced_width(&self) -> Result<usize, String> {
        self.validate()?;
        if fields_are_disjoint(&self.relations) {
            return Ok(self
                .relations
                .iter()
                .map(|r| r.fields.len().saturating_sub(1))
                .max()
                .unwrap_or(0));
        }
        Ok(RelationGraph::build(&self.base, &self.relations)?.width())
    }

    /// Validate the base layout and every relation.
    pub fn validate(&self) -> Result<(), String> {
        validate_layout(&self.base)?;
        let mut names: HashSet<&str> = HashSet::new();
        for r in &self.relations {
            if r.name.is_empty() {
                return Err("relation name must be non-empty".into());
            }
            if !names.insert(r.name.as_str()) {
                return Err(format!("duplicate relation {}", r.name));
            }
            if r.fields.is_empty() {
                return Err(format!("relation {} has no fields", r.name));
            }
            if r.allowed.is_empty() {
                return Err(format!("relation {} has no allowed tuples", r.name));
            }
            let mut local: HashSet<&str> = HashSet::new();
            for name in &r.fields {
                if !local.insert(name.as_str()) {
                    return Err(format!("relation {} repeats field {}", r.name, name));
                }
                let f = self
                    .base
                    .fields
                    .iter()
                    .find(|f| &f.name == name)
                    .ok_or_else(|| format!("relation {} names unknown field {}", r.name, name))?;
                if !relation_kind_ok(f.ftype.clone()) {
                    return Err(format!(
                        "relation {} field {} has type {} which cannot be relation-constrained",
                        r.name,
                        name,
                        f.ftype.as_str()
                    ));
                }
            }
            let mut tuples: HashSet<&[u64]> = HashSet::new();
            for tuple in &r.allowed {
                if tuple.len() != r.fields.len() {
                    return Err(format!(
                        "relation {} tuple has {} values for {} fields",
                        r.name,
                        tuple.len(),
                        r.fields.len()
                    ));
                }
                if !tuples.insert(tuple.as_slice()) {
                    return Err(format!("relation {} has a duplicate tuple", r.name));
                }
                for (value, name) in tuple.iter().zip(&r.fields) {
                    let f = self
                        .base
                        .fields
                        .iter()
                        .find(|f| &f.name == name)
                        .expect("field checked above");
                    if *value > field_max(f) {
                        return Err(format!(
                            "relation {} value {} exceeds the {} bits of {}",
                            r.name, value, f.length, name
                        ));
                    }
                    if let Some(c) = &f.constraint {
                        if let Some(allowed) = &c.allowed {
                            if !allowed.contains(value) {
                                return Err(format!(
                                    "relation {} value {} is outside {}'s declared set",
                                    r.name, value, name
                                ));
                            }
                        }
                        if let Some(min) = c.min {
                            if *value < min {
                                return Err(format!(
                                    "relation {} value {} is below {}'s minimum",
                                    r.name, value, name
                                ));
                            }
                        }
                        if let Some(max) = c.max {
                            if *value > max {
                                return Err(format!(
                                    "relation {} value {} is above {}'s maximum",
                                    r.name, value, name
                                ));
                            }
                        }
                    }
                }
            }
        }
        if !fields_are_disjoint(&self.relations) {
            RelationGraph::build(&self.base, &self.relations)?;
        }
        Ok(())
    }
}

fn fields_are_disjoint(relations: &[V8Relation]) -> bool {
    let mut seen = HashSet::new();
    relations
        .iter()
        .all(|r| r.fields.iter().all(|name| seen.insert(name.as_str())))
}

fn reduced_base_layout(base: &V8Layout, relations: &[V8Relation]) -> V8Layout {
    let related: HashSet<&str> = relations
        .iter()
        .flat_map(|r| r.fields.iter().map(String::as_str))
        .collect();
    let fields = base
        .fields
        .iter()
        .map(|f| {
            if related.contains(f.name.as_str()) {
                V8Field {
                    ftype: FieldType::Fixed,
                    constraint: None,
                    value: Some(0),
                    ..f.clone()
                }
            } else {
                f.clone()
            }
        })
        .collect();
    V8Layout {
        name: base.name.clone(),
        fields,
    }
}

/// Stateful relational identifier generator.
///
/// Validates the relational layout once and draws one exact index over the
/// combined domain of the remaining base fields, the filler, and the relation
/// graph. The index is decoded by base mixed-radix placement and relation
/// graph unranking, so the output is exactly uniform on the admissible set.
pub struct RelationalIdGenerator<E: Entropy> {
    layout: RelationalLayout,
    inner: JointGenerator<E>,
    graph: RelationGraph,
    reservoir: BitReservoir,
    domain: u128,
}

impl<E: Entropy> RelationalIdGenerator<E> {
    /// Build a stateful relational generator from a relational layout.
    pub fn new(layout: RelationalLayout, entropy: E) -> Result<Self, String> {
        layout.validate()?;
        let graph = RelationGraph::build(&layout.base, &layout.relations)?;
        let reduced = reduced_base_layout(&layout.base, &layout.relations);
        let inner = JointGenerator::new(reduced, entropy)?;
        let domain = inner
            .domain()
            .checked_mul(graph.total())
            .ok_or("relational domain exceeds 128 bits")?;
        Ok(Self {
            layout,
            inner,
            graph,
            reservoir: BitReservoir::new(),
            domain,
        })
    }

    /// The validated relational layout.
    pub fn layout(&self) -> &RelationalLayout {
        &self.layout
    }

    /// Next identifier at the host clock.
    pub fn next_id(&mut self) -> Result<String, String> {
        self.next_at(crate::generators::now_ms())
    }

    /// Next identifier at an explicit clock; the clock never moves backwards.
    pub fn next_at(&mut self, now_ms: u64) -> Result<String, String> {
        self.inner.prepare_at(now_ms);
        let index = if self.domain <= 1 {
            0
        } else {
            uniform_below(self.inner.entropy_mut(), &mut self.reservoir, self.domain)
        };
        let base_domain = self.inner.domain();
        let base_index = index % base_domain;
        let relation_index = index / base_domain;
        let id = self.inner.render_index(base_index);
        let mut bytes = uuid_to_bytes(&id)?;
        self.graph
            .unrank_into(relation_index, &self.layout.base, &mut bytes);
        Ok(to_uuid_string(&bytes))
    }

    /// Next `n` identifiers at the host clock.
    pub fn next_ids(&mut self, n: usize) -> Result<Vec<String>, String> {
        self.next_ids_at(n, crate::generators::now_ms())
    }

    /// Next `n` identifiers at an explicit clock.
    pub fn next_ids_at(&mut self, n: usize, now_ms: u64) -> Result<Vec<String>, String> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(self.next_at(now_ms)?);
        }
        Ok(out)
    }
}

/// Generate one identifier with the base repair and the relational pass.
///
/// Panics on an invalid layout; use [try_gen_relational_single_at] when the
/// layout is untrusted.
pub fn gen_relational_single(layout: &RelationalLayout) -> String {
    try_gen_relational_single_at(layout, crate::generators::now_ms())
        .expect("invalid relational layout")
}

/// Generate one identifier at an explicit clock.
///
/// Panics on an invalid layout; use [try_gen_relational_single_at] when the
/// layout is untrusted.
pub fn gen_relational_single_at(layout: &RelationalLayout, now_ms: u64) -> String {
    try_gen_relational_single_at(layout, now_ms).expect("invalid relational layout")
}

/// Fallible single-ID generation: an invalid layout is an error, never an abort.
pub fn try_gen_relational_single_at(
    layout: &RelationalLayout,
    now_ms: u64,
) -> Result<String, String> {
    let mut generator = RelationalIdGenerator::new(layout.clone(), OsRng)?;
    generator.next_at(now_ms)
}

/// Generate one identifier and seal its keyed integrity tag.
pub fn gen_relational_sealed(layout: &RelationalLayout, key: &[u8; 32]) -> Result<String, String> {
    try_gen_relational_sealed_at(layout, crate::generators::now_ms(), key)
}

/// Generate one sealed identifier at an explicit clock.
pub fn gen_relational_sealed_at(
    layout: &RelationalLayout,
    now_ms: u64,
    key: &[u8; 32],
) -> Result<String, String> {
    try_gen_relational_sealed_at(layout, now_ms, key)
}

/// Canonical 16-byte digest of a relation set, used as seal context.
fn relations_context(relations: &[V8Relation]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut sorted: Vec<&V8Relation> = relations.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut h = Sha256::new();
    h.update(b"genoid-relations-v1\0");
    for r in sorted {
        h.update((r.name.len() as u32).to_be_bytes());
        h.update(r.name.as_bytes());
        h.update((r.fields.len() as u32).to_be_bytes());
        for f in &r.fields {
            h.update((f.len() as u32).to_be_bytes());
            h.update(f.as_bytes());
        }
        let mut tuples = r.allowed.clone();
        tuples.sort();
        h.update((tuples.len() as u32).to_be_bytes());
        for t in tuples {
            h.update((t.len() as u32).to_be_bytes());
            for v in t {
                h.update(v.to_be_bytes());
            }
        }
    }
    h.finalize()[..16].to_vec()
}

/// Fallible sealed generation at an explicit clock.
pub fn try_gen_relational_sealed_at(
    layout: &RelationalLayout,
    now_ms: u64,
    key: &[u8; 32],
) -> Result<String, String> {
    let id = try_gen_relational_single_at(layout, now_ms)?;
    seal_with_context(
        &id,
        &layout.base,
        key,
        &relations_context(&layout.relations),
    )
}

/// Verify the base field constraints, the relation tuples, and the version.
pub fn verify_relational(id: &str, layout: &RelationalLayout) -> Result<(), String> {
    layout.validate()?;
    let b = uuid_to_bytes(id)?;
    if !crate::structured::validate_id(id, &layout.base) {
        return Err("identifier violates the base layout".into());
    }
    for r in &layout.relations {
        let tuple: Vec<u64> = r
            .fields
            .iter()
            .map(|name| {
                let f = layout
                    .base
                    .fields
                    .iter()
                    .find(|f| &f.name == name)
                    .expect("relation validated");
                read_field_u64(&b, f)
            })
            .collect();
        if !r.allowed.contains(&tuple) {
            return Err(format!("relation {} is not satisfied", r.name));
        }
    }
    Ok(())
}

/// Verify the relation and the keyed integrity tag.
pub fn verify_relational_sealed(
    id: &str,
    layout: &RelationalLayout,
    key: &[u8; 32],
) -> Result<(), String> {
    verify_relational(id, layout)?;
    if verify_with_context(id, &layout.base, key, &relations_context(&layout.relations))? {
        Ok(())
    } else {
        Err("integrity tag does not verify".into())
    }
}

/// Verify only the base tag, without binding the relation set. Legacy data only.
#[allow(deprecated)]
pub fn verify_relational_sealed_legacy(
    id: &str,
    layout: &RelationalLayout,
    key: &[u8; 32],
) -> Result<(), String> {
    verify_relational(id, layout)?;
    if crate::verify(id, &layout.base, key)? {
        Ok(())
    } else {
        Err("integrity tag does not verify".into())
    }
}
