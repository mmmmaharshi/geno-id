//! Canonical fill-plan IR, reference interpreter, and workload-driven allocation.

use std::collections::{BTreeMap, HashSet};

use sha2::{Digest, Sha256};

use crate::bounded::bounded_u64;
use crate::generators::now_ms;
use crate::registry::layout_id;
use crate::rng::Entropy;
use crate::structured::{
    complete_layout, force_version_variant, repair_constraints_entropy, validate_layout,
    Constraint, FieldType, V8Field, V8Layout,
};
use crate::{to_uuid_string, write_field_value};

/// Version of the fill-plan IR.
pub const FILL_PLAN_VERSION: u16 = 1;

/// One operation in a fill plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillOp {
    /// Leave the generated entropy bits in place.
    Entropy,
    /// Write the current millisecond tick.
    TimestampMs,
    /// Write the current tick in microseconds.
    TimestampUs,
    /// Write counter slot n.
    Counter {
        /// Index into the interpreter's counter vector.
        slot: usize,
    },
    /// Write a declared constant.
    Fixed,
    /// Keep an admissible value or draw an exact bounded replacement.
    Bounded,
}

impl FillOp {
    fn tag(self) -> &'static str {
        match self {
            Self::Entropy => "entropy",
            Self::TimestampMs => "timestamp-ms",
            Self::TimestampUs => "timestamp-us",
            Self::Counter { .. } => "counter",
            Self::Fixed => "fixed",
            Self::Bounded => "bounded",
        }
    }
}

/// One field and the operation that populates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillStep {
    /// The declared field, including geometry and constraint.
    pub field: V8Field,
    /// How the interpreter fills it.
    pub op: FillOp,
}

/// Canonical fill plan derived from a layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillPlan {
    /// IR version.
    pub version: u16,
    /// Content ID of the source layout.
    pub layout_id: [u8; 16],
    /// Source layout name.
    pub layout_name: String,
    /// Ordered fill operations.
    pub steps: Vec<FillStep>,
    /// Bits left to entropy after typed fields.
    pub residual_bits: usize,
}

fn type_tag(t: &FieldType) -> &'static str {
    match t {
        FieldType::TimestampMs => "timestamp-ms",
        FieldType::TimestampUs => "timestamp-us",
        FieldType::Counter => "counter",
        FieldType::Shard => "shard",
        FieldType::Node => "node",
        FieldType::Process => "process",
        FieldType::Fixed => "fixed",
        FieldType::Random => "random",
        FieldType::Mac => "mac",
        FieldType::Encrypted => "encrypted",
    }
}

fn hex16(b: &[u8; 16]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(32);
    for x in b {
        let _ = write!(&mut s, "{x:02x}");
    }
    s
}

impl FillPlan {
    /// Compile a validated layout into a canonical fill plan.
    pub fn compile(layout: &V8Layout) -> Result<Self, String> {
        validate_layout(layout)?;
        let mut steps = Vec::with_capacity(layout.fields.len());
        let mut slot = 0usize;
        for f in &layout.fields {
            let op = match f.ftype {
                FieldType::TimestampMs => FillOp::TimestampMs,
                FieldType::TimestampUs => FillOp::TimestampUs,
                FieldType::Counter => {
                    let op = FillOp::Counter { slot };
                    slot += 1;
                    op
                }
                FieldType::Fixed => FillOp::Fixed,
                _ => {
                    if f.constraint.is_some() {
                        FillOp::Bounded
                    } else {
                        FillOp::Entropy
                    }
                }
            };
            steps.push(FillStep {
                field: f.clone(),
                op,
            });
        }
        let used: usize = steps
            .iter()
            .filter(|s| !matches!(s.op, FillOp::Entropy))
            .map(|s| s.field.length)
            .sum();
        Ok(Self {
            version: FILL_PLAN_VERSION,
            layout_id: layout_id(layout),
            layout_name: layout.name.clone(),
            steps,
            residual_bits: 122usize.saturating_sub(used),
        })
    }

    /// Stable textual encoding of the plan. Two plans with the same bytes are
    /// the same plan.
    pub fn canonical(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        let _ = writeln!(s, "genoid-fill-plan-v{}", self.version);
        let _ = writeln!(s, "layout {} {}", hex16(&self.layout_id), self.layout_name);
        let _ = writeln!(s, "residual {}", self.residual_bits);
        for step in &self.steps {
            let f = &step.field;
            let _ = write!(
                s,
                "{} {} {} {} {} ",
                step.op.tag(),
                f.name,
                f.start,
                f.length,
                type_tag(&f.ftype)
            );
            match &f.constraint {
                None => {
                    let _ = write!(s, "none ");
                }
                Some(c) => {
                    let _ = write!(s, "c[");
                    if let Some(a) = &c.allowed {
                        let _ = write!(s, "allowed=");
                        for (i, v) in a.iter().enumerate() {
                            if i > 0 {
                                let _ = write!(s, ",");
                            }
                            let _ = write!(s, "{v}");
                        }
                    }
                    if let Some(v) = c.min {
                        let _ = write!(s, ";min={v}");
                    }
                    if let Some(v) = c.max {
                        let _ = write!(s, ";max={v}");
                    }
                    let _ = write!(s, ";mono={}] ", c.monotonic);
                }
            }
            match f.value {
                None => {
                    let _ = writeln!(s, "none");
                }
                Some(v) => {
                    let _ = writeln!(s, "{v}");
                }
            }
        }
        s
    }

    /// SHA-256 fingerprint of the canonical plan (first 16 bytes).
    pub fn fingerprint(&self) -> [u8; 16] {
        let d = Sha256::digest(self.canonical().as_bytes());
        let mut out = [0u8; 16];
        out.copy_from_slice(&d[..16]);
        out
    }
}

fn max_for_len(len: usize) -> u64 {
    if len >= 64 {
        u64::MAX
    } else {
        (1u64 << len) - 1
    }
}

/// Reference interpreter for a fill plan.
///
/// The interpreter is the direct-fill semantics: one entropy draw, typed
/// fields written, bounded fields repaired with exact draws, version stamped.
/// The stateful counter and clock rules match StructuredGenerator.
pub struct Interpreter<E: Entropy> {
    plan: FillPlan,
    entropy: E,
    tick: u64,
    counters: Vec<u64>,
    maxes: Vec<u64>,
    started: bool,
}

impl<E: Entropy> Interpreter<E> {
    /// Build an interpreter for a compiled plan.
    pub fn new(plan: FillPlan, entropy: E) -> Self {
        let maxes = plan
            .steps
            .iter()
            .filter_map(|s| match s.op {
                FillOp::Counter { .. } => Some(max_for_len(s.field.length)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let counters = vec![0; maxes.len()];
        Self {
            plan,
            entropy,
            tick: 0,
            counters,
            maxes,
            started: false,
        }
    }

    /// The plan this interpreter executes.
    pub fn plan(&self) -> &FillPlan {
        &self.plan
    }

    fn advance(&mut self) {
        if !self.started {
            for i in 0..self.maxes.len() {
                let half = self.maxes[i] / 2 + 1;
                self.counters[i] = bounded_u64(&mut self.entropy, half);
            }
            self.started = true;
        }
        let exhausted = self
            .maxes
            .iter()
            .enumerate()
            .any(|(i, &m)| self.counters[i] >= m);
        if exhausted {
            self.tick = self.tick.saturating_add(1);
            self.counters.fill(0);
            return;
        }
        for i in 0..self.maxes.len() {
            let m = self.maxes[i];
            self.counters[i] = self.counters[i].saturating_add(1).min(m);
        }
    }

    /// Fill one 16-byte value at an explicit clock.
    pub fn next_at(&mut self, now: u64) -> [u8; 16] {
        if now > self.tick {
            self.tick = now;
        }
        self.advance();
        let mut b = [0u8; 16];
        self.entropy.fill(&mut b);
        for step in &self.plan.steps {
            match step.op {
                FillOp::Entropy => {}
                FillOp::TimestampMs => write_field_value(&mut b, &step.field, self.tick),
                FillOp::TimestampUs => {
                    write_field_value(&mut b, &step.field, self.tick.saturating_mul(1000))
                }
                FillOp::Counter { slot } => {
                    write_field_value(&mut b, &step.field, self.counters[slot])
                }
                FillOp::Fixed => {
                    write_field_value(&mut b, &step.field, step.field.value.unwrap_or(0))
                }
                FillOp::Bounded => {
                    let one = V8Layout {
                        name: "step".into(),
                        fields: vec![step.field.clone()],
                    };
                    repair_constraints_entropy(&one, &mut b, &mut self.entropy);
                }
            }
        }
        force_version_variant(&mut b);
        b
    }

    /// Fill one UUID text at an explicit clock.
    pub fn next_id_at(&mut self, now: u64) -> String {
        let b = self.next_at(now);
        to_uuid_string(&b)
    }

    /// Fill one UUID text at the host clock.
    pub fn next_id(&mut self) -> String {
        self.next_id_at(now_ms())
    }
}

/// Field role in a planned layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Millisecond timestamp, pinned first.
    Timestamp,
    /// Monotonic counter, pinned last.
    Counter,
    /// Range/partition field.
    Partition,
    /// Point-lookup field.
    Lookup,
    /// Unconstrained filler.
    Random,
}

/// Declared field for the allocator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    /// Unique field name.
    pub name: String,
    /// Workload role.
    pub role: Role,
    /// Number of distinct values; used for Partition/Lookup widths.
    pub cardinality: u64,
    /// Optional explicit width; cardinality still enforces a minimum.
    pub width: Option<usize>,
    /// Query weight; higher is hotter.
    pub weight: u64,
}

/// Query kind in a trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryKind {
    /// Point lookup.
    Point,
    /// Range scan.
    Range,
}

/// One observed query in a workload trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    /// Field the predicate touches.
    pub field: String,
    /// Observation count.
    pub count: u64,
    /// Point or range.
    pub kind: QueryKind,
}

/// Workload input to the allocator.
#[derive(Debug, Clone, PartialEq)]
pub struct Workload {
    /// Declared fields.
    pub fields: Vec<FieldSpec>,
    /// Number of identifiers the layout must support.
    pub n_ids: u64,
    /// Target collision probability.
    pub collision_tau: f64,
}

/// Allocation report alongside the compiled layout.
#[derive(Debug, Clone, PartialEq)]
pub struct BitAllocationReport {
    /// Field order after Smith sorting and pinning.
    pub order: Vec<String>,
    /// Chosen widths.
    pub widths: Vec<(String, usize)>,
    /// Bits left to entropy after typed fields.
    pub residual_bits: usize,
    /// Residual required by the collision budget.
    pub required_residual: usize,
    /// Content ID of the produced layout.
    pub layout_id: [u8; 16],
    /// Expected cost in milliseconds under the supplied trace and model.
    pub expected_cost_ms: Option<f64>,
}

/// Compiled layout plus its allocation report.
#[derive(Debug, Clone)]
pub struct PlannedLayout {
    /// Layout ready for StructuredGenerator or FillPlan::compile.
    pub layout: V8Layout,
    /// Allocation decisions.
    pub report: BitAllocationReport,
}

fn ceil_log2(c: u64) -> usize {
    if c <= 1 {
        1
    } else {
        (64 - (c - 1).leading_zeros()) as usize
    }
}

/// Birthday-bound residual bits for n_ids at collision probability tau.
pub fn required_residual(n_ids: u64, tau: f64) -> usize {
    if n_ids < 2 || tau <= 0.0 || tau >= 1.0 {
        return 0;
    }
    let nn = (n_ids as f64) * ((n_ids - 1) as f64);
    let r = nn.log2() - (2.0 * tau).log2();
    r.ceil().max(0.0) as usize
}

fn skip_forced(mut cursor: usize, width: usize) -> usize {
    if cursor < 52 && cursor + width > 48 {
        cursor = 52;
    }
    if cursor < 66 && cursor + width > 64 {
        cursor = 66;
    }
    cursor
}

fn width_for(spec: &FieldSpec) -> Result<usize, String> {
    let w = match spec.role {
        Role::Timestamp => spec.width.unwrap_or(48),
        Role::Counter => spec.width.unwrap_or(16),
        Role::Partition | Role::Lookup => {
            let need = ceil_log2(spec.cardinality.max(1));
            spec.width.unwrap_or(need).max(need)
        }
        Role::Random => spec.width.unwrap_or(0),
    };
    if w > 64 && !matches!(spec.role, Role::Random) {
        return Err(format!("field {} is wider than 64 bits", spec.name));
    }
    Ok(w)
}

/// Measured per-operation cost model.
///
/// The position coefficients are fitted from results/db-sqlite-composite.json:
/// embedded (shard at bit 52) vs embedded56 (shard at bit 56) for the bit
/// slope, and composite shard-first for the prefix range cost. Selectivity
/// scales the range cost around the measured 20% baseline.
#[derive(Debug, Clone, PartialEq)]
pub struct CostModel {
    /// Point lookup with the field in the leading bytes.
    pub point_prefix_us: f64,
    /// Point lookup with the field at bit 52.
    pub point_at_52_us: f64,
    /// Extra point cost per bit after 52.
    pub point_slope_us_per_bit: f64,
    /// Range scan with the field in the leading bytes.
    pub range_prefix_ms: f64,
    /// Range scan with the field at bit 52.
    pub range_at_52_ms: f64,
    /// Extra range cost per bit after 52.
    pub range_slope_ms_per_bit: f64,
    /// Selectivity the measured range costs were taken at.
    pub scan_reference_selectivity: f64,
    /// Fixed scan overhead as a fraction of the baseline.
    pub scan_floor: f64,
}

impl Default for CostModel {
    fn default() -> Self {
        Self {
            point_prefix_us: 11.71,
            point_at_52_us: 11.71,
            point_slope_us_per_bit: 0.62,
            range_prefix_ms: 7.38,
            range_at_52_ms: 22.72,
            range_slope_ms_per_bit: 1.8075,
            scan_reference_selectivity: 0.2,
            scan_floor: 0.25,
        }
    }
}

impl CostModel {
    /// Point lookup cost in microseconds.
    pub fn point_us(&self, start: usize) -> f64 {
        if start == 0 {
            self.point_prefix_us
        } else {
            (self.point_at_52_us + self.point_slope_us_per_bit * start.saturating_sub(52) as f64)
                .max(self.point_prefix_us)
        }
    }

    /// Range scan base cost in milliseconds before the selectivity factor.
    pub fn range_base_ms(&self, start: usize) -> f64 {
        if start == 0 {
            self.range_prefix_ms
        } else {
            (self.range_at_52_ms + self.range_slope_ms_per_bit * start.saturating_sub(52) as f64)
                .max(self.range_prefix_ms)
        }
    }

    /// Range scan cost in milliseconds at the given selectivity.
    pub fn range_ms(&self, start: usize, selectivity: f64) -> f64 {
        let s = selectivity.clamp(0.0, 1.0);
        let reference =
            (self.scan_floor + (1.0 - self.scan_floor) * self.scan_reference_selectivity).max(1e-9);
        self.range_base_ms(start) * (self.scan_floor + (1.0 - self.scan_floor) * s) / reference
    }

    /// Expected cost contribution of one trace query, in milliseconds.
    pub fn field_cost(&self, start: usize, kind: QueryKind, count: u64, selectivity: f64) -> f64 {
        let n = count as f64;
        match kind {
            QueryKind::Point => n * self.point_us(start) / 1000.0,
            QueryKind::Range => n * self.range_ms(start, selectivity),
        }
    }
}

/// One trace query with selectivity.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceQuery {
    /// Field the predicate touches.
    pub field: String,
    /// Point or range.
    pub kind: QueryKind,
    /// Observation count.
    pub count: u64,
    /// Expected fraction of rows matched by a range predicate.
    pub selectivity: f64,
}

/// A query trace used by the calibrated allocator.
#[derive(Debug, Clone, PartialEq)]
pub struct Trace {
    /// Observed queries.
    pub queries: Vec<TraceQuery>,
}

/// Expected cost of a layout under a trace and cost model, in milliseconds.
pub fn expected_cost(layout: &V8Layout, trace: &Trace, model: &CostModel) -> f64 {
    trace
        .queries
        .iter()
        .filter_map(|q| {
            layout
                .fields
                .iter()
                .find(|f| f.name == q.field)
                .map(|f| model.field_cost(f.start, q.kind, q.count, q.selectivity))
        })
        .sum()
}

fn prepare_widths(workload: &Workload) -> Result<(Vec<usize>, usize, usize), String> {
    if workload.fields.is_empty() {
        return Err("workload has no fields".into());
    }
    if !(workload.collision_tau > 0.0 && workload.collision_tau < 1.0) {
        return Err("collision_tau must be in (0,1)".into());
    }
    let mut seen = HashSet::new();
    for f in &workload.fields {
        if f.name.is_empty() {
            return Err("field name must be non-empty".into());
        }
        if !seen.insert(f.name.clone()) {
            return Err(format!("duplicate field {}", f.name));
        }
    }
    let mut widths = Vec::with_capacity(workload.fields.len());
    for f in &workload.fields {
        widths.push(width_for(f)?);
    }
    let used: usize = widths.iter().sum();
    let residual = 122usize.saturating_sub(used);
    let required = required_residual(workload.n_ids, workload.collision_tau);
    if residual < required {
        return Err(format!(
            "residual {residual} bits is below the {required}-bit collision budget"
        ));
    }
    Ok((widths, residual, required))
}

fn place_fields(
    workload: &Workload,
    widths: &[usize],
    order: &[usize],
) -> Result<Vec<V8Field>, String> {
    let mut fields = Vec::with_capacity(order.len());
    let mut cursor = 0usize;
    for &i in order {
        let w = widths[i];
        cursor = skip_forced(cursor, w);
        if cursor + w > 128 {
            return Err(format!(
                "field {} does not fit in the remaining bits",
                workload.fields[i].name
            ));
        }
        let spec = &workload.fields[i];
        let (ftype, constraint, value) = match spec.role {
            Role::Timestamp => (FieldType::TimestampMs, None, None),
            Role::Counter => (
                FieldType::Counter,
                Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                None,
            ),
            Role::Partition => (
                FieldType::Shard,
                Some(Constraint {
                    min: Some(0),
                    max: Some(spec.cardinality.saturating_sub(1)),
                    ..Default::default()
                }),
                None,
            ),
            Role::Lookup => (
                FieldType::Random,
                Some(Constraint {
                    min: Some(0),
                    max: Some(spec.cardinality.saturating_sub(1)),
                    ..Default::default()
                }),
                None,
            ),
            Role::Random => (FieldType::Random, None, None),
        };
        fields.push(V8Field {
            name: spec.name.clone(),
            start: cursor,
            length: w,
            ftype,
            constraint,
            value,
        });
        cursor += w;
    }
    Ok(fields)
}

fn build_planned(
    name: &str,
    workload: &Workload,
    widths: &[usize],
    residual: usize,
    required: usize,
    order: &[usize],
    cost: Option<(f64, &CostModel, &Trace)>,
) -> Result<PlannedLayout, String> {
    let fields = place_fields(workload, widths, order)?;
    let layout = complete_layout(name, fields);
    validate_layout(&layout)?;
    let expected = cost.map(|(_, model, trace)| expected_cost(&layout, trace, model));
    let report = BitAllocationReport {
        order: order
            .iter()
            .map(|&i| workload.fields[i].name.clone())
            .collect(),
        widths: widths
            .iter()
            .enumerate()
            .filter(|(_, w)| **w > 0)
            .map(|(i, w)| (workload.fields[i].name.clone(), *w))
            .collect(),
        residual_bits: residual,
        required_residual: required,
        layout_id: layout_id(&layout),
        expected_cost_ms: expected,
    };
    Ok(PlannedLayout { layout, report })
}

fn smith_order(workload: &Workload, widths: &[usize]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..workload.fields.len())
        .filter(|&i| widths[i] > 0)
        .collect();
    order.sort_by(|&a, &b| {
        let rank = |r: Role| match r {
            Role::Timestamp => 0u8,
            Role::Counter => 2u8,
            _ => 1u8,
        };
        rank(workload.fields[a].role)
            .cmp(&rank(workload.fields[b].role))
            .then_with(|| {
                let wa = workload.fields[a].weight as f64 / widths[a] as f64;
                let wb = workload.fields[b].weight as f64 / widths[b] as f64;
                wb.partial_cmp(&wa)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| workload.fields[a].name.cmp(&workload.fields[b].name))
            })
    });
    order
}

/// Allocate a layout from a workload.
///
/// Timestamps are pinned first, counters last, and the remaining fields are
/// sorted by Smith's rule (weight / width descending). The allocator skips the
/// forced version/variant bits, rejects a plan whose residual bits fall below
/// the birthday bound, and fills every remaining gap with entropy.
pub fn plan_layout(name: &str, workload: &Workload) -> Result<PlannedLayout, String> {
    let (widths, residual, required) = prepare_widths(workload)?;
    let order = smith_order(workload, &widths);
    build_planned(name, workload, &widths, residual, required, &order, None)
}

fn permutations(items: &[usize]) -> Vec<Vec<usize>> {
    if items.len() > 6 {
        return vec![items.to_vec()];
    }
    if items.is_empty() {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for i in 0..items.len() {
        let mut rest = items.to_vec();
        let x = rest.remove(i);
        for mut p in permutations(&rest) {
            p.insert(0, x);
            out.push(p);
        }
    }
    out
}

/// Allocate a layout by measured expected cost.
///
/// Timestamps stay pinned first and counters last; every permutation of the
/// remaining fields (up to six) is scored with the cost model and the trace.
/// The winning layout records its expected cost in the report.
pub fn plan_layout_with_cost(
    name: &str,
    workload: &Workload,
    trace: &Trace,
    model: &CostModel,
) -> Result<PlannedLayout, String> {
    let (widths, residual, required) = prepare_widths(workload)?;
    let known: HashSet<&str> = workload.fields.iter().map(|f| f.name.as_str()).collect();
    for q in &trace.queries {
        if !known.contains(q.field.as_str()) {
            return Err(format!("trace names unknown field {}", q.field));
        }
    }
    let mut front = Vec::new();
    let mut middle = Vec::new();
    let mut back = Vec::new();
    for (i, spec) in workload.fields.iter().enumerate() {
        if widths[i] == 0 {
            continue;
        }
        match spec.role {
            Role::Timestamp => front.push(i),
            Role::Counter => back.push(i),
            _ => middle.push(i),
        }
    }
    let mut best: Option<PlannedLayout> = None;
    let mut best_cost = f64::INFINITY;
    for perm in permutations(&middle) {
        let mut order = front.clone();
        order.extend(perm);
        order.extend(back.iter().copied());
        let planned = build_planned(
            name,
            workload,
            &widths,
            residual,
            required,
            &order,
            Some((0.0, model, trace)),
        )?;
        let c = planned.report.expected_cost_ms.unwrap_or(f64::INFINITY);
        if c < best_cost {
            best_cost = c;
            best = Some(planned);
        }
    }
    best.ok_or_else(|| "no allocatable field".into())
}

/// Turn a trace into field weights and roles, then allocate by measured cost.
pub fn plan_from_trace_cost(
    name: &str,
    mut fields: Vec<FieldSpec>,
    trace: &Trace,
    n_ids: u64,
    collision_tau: f64,
    model: &CostModel,
) -> Result<PlannedLayout, String> {
    let known: HashSet<String> = fields.iter().map(|f| f.name.clone()).collect();
    for q in &trace.queries {
        if !known.contains(&q.field) {
            return Err(format!("trace names unknown field {}", q.field));
        }
    }
    for f in &mut fields {
        let mut weight = 0u64;
        let mut role = None;
        for q in &trace.queries {
            if q.field == f.name {
                weight += q.count;
                role = Some(match q.kind {
                    QueryKind::Range => Role::Partition,
                    QueryKind::Point => Role::Lookup,
                });
            }
        }
        f.weight = weight;
        if let Some(r) = role {
            if !matches!(f.role, Role::Timestamp | Role::Counter) {
                f.role = r;
            }
        }
    }
    plan_layout_with_cost(
        name,
        &Workload {
            fields,
            n_ids,
            collision_tau,
        },
        trace,
        model,
    )
}

/// Turn a query trace into field weights and roles, then allocate by Smith order.
pub fn plan_from_trace(
    name: &str,
    mut fields: Vec<FieldSpec>,
    queries: &[Query],
    n_ids: u64,
    collision_tau: f64,
) -> Result<PlannedLayout, String> {
    let mut weights: BTreeMap<String, u64> = BTreeMap::new();
    let mut roles: BTreeMap<String, Role> = BTreeMap::new();
    let known: HashSet<String> = fields.iter().map(|f| f.name.clone()).collect();
    for q in queries {
        if !known.contains(&q.field) {
            return Err(format!("query names unknown field {}", q.field));
        }
        *weights.entry(q.field.clone()).or_insert(0) += q.count;
        let role = match q.kind {
            QueryKind::Range => Role::Partition,
            QueryKind::Point => Role::Lookup,
        };
        roles.insert(q.field.clone(), role);
    }
    for f in &mut fields {
        if let Some(w) = weights.get(&f.name) {
            f.weight = *w;
        }
        if let Some(r) = roles.get(&f.name) {
            if !matches!(f.role, Role::Timestamp | Role::Counter) {
                f.role = *r;
            }
        }
    }
    plan_layout(
        name,
        &Workload {
            fields,
            n_ids,
            collision_tau,
        },
    )
}
