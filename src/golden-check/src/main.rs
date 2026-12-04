use std::collections::HashMap;
use std::fs;
use std::path::Path;

// === Deterministic PRNG (splitmix32, matches TypeScript createSeededRandom) ===
struct SplitMix32 {
    s: u32,
}

impl SplitMix32 {
    fn new(s0: u32, s1: u32) -> Self {
        Self {
            s: s0.wrapping_mul(0x9E3779B9).wrapping_add(s1),
        }
    }
    fn fill_bytes(&mut self, buf: &mut [u8]) {
        let mut off = 0;
        while off < buf.len() {
            self.s = self.s.wrapping_add(0x9E3779B9);
            let mut z = self.s;
            z = (z ^ (z >> 15)).wrapping_mul(0x85EBCA6B);
            z = (z ^ (z >> 13)).wrapping_mul(0xC2B2AE35);
            z ^= z >> 16;
            let n = (buf.len() - off).min(4);
            for i in 0..n {
                buf[off + i] = ((z >> (i * 8)) & 0xff) as u8;
            }
            off += n;
        }
    }
}

// === Counter state (RFC 9562 §6.2, matches TypeScript _poolMonoTick) ===
// A monotonic counter field owns one global incrementing value per
// layout. A new counter run is CSPRNG-seeded (raw field value %
// reseed_range, top bit clear) and the value increments within a
// tick; on exhaustion the run reseeds — only sortable with a
// strictly larger timestamp, so generation freezes until the clock
// advances. The frozen-clock golden model never exhausts within
// POOL_SIZE entries, so the reseed-on-exhaustion arm is unreachable
// here (it exists to mirror the TypeScript model exactly).

// === Layout ===
#[derive(Clone, Debug)]
enum FieldType {
    TimestampMs,
    Counter,
    Shard,
    Node,
    /// A constant written at composition time; carries no entropy.
    Fixed(u64),
}

#[derive(Clone, Debug, Default)]
struct Constraint {
    allowed: Option<Vec<u32>>,
    min: Option<u64>,
    max: Option<u64>,
    monotonic: bool,
}

#[derive(Clone, Debug)]
struct Field {
    name: String,
    start: u32,
    length: u32,
    ftype: FieldType,
    constraint: Option<Constraint>,
}

// === Bit helpers ===
fn write_bits(buf: &mut [u8; 16], start: u32, len: u32, value: u64) {
    for i in 0..len {
        let pos = start + i;
        let byte_idx = (pos >> 3) as usize;
        let bit_idx = 7 - (pos & 7);
        let bit = ((value >> (len - 1 - i)) & 1) as u8;
        buf[byte_idx] = (buf[byte_idx] & !(1 << bit_idx)) | (bit << bit_idx);
    }
}

fn read_bits(buf: &[u8; 16], start: u32, len: u32) -> u64 {
    let mut v: u64 = 0;
    for i in 0..len {
        let pos = start + i;
        let byte_idx = (pos >> 3) as usize;
        let bit_idx = 7 - (pos & 7);
        let bit = (buf[byte_idx] >> bit_idx) & 1;
        v = (v << 1) | bit as u64;
    }
    v
}

fn force_version_variant(buf: &mut [u8; 16]) {
    buf[6] = (buf[6] & 0x0f) | 0x80;
    buf[8] = (buf[8] & 0x3f) | 0x80;
}

fn to_uuid_string(buf: &[u8; 16]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        buf[0],
        buf[1],
        buf[2],
        buf[3],
        buf[4],
        buf[5],
        buf[6],
        buf[7],
        buf[8],
        buf[9],
        buf[10],
        buf[11],
        buf[12],
        buf[13],
        buf[14],
        buf[15],
    )
}

// === Seeded bounded draws (matches TypeScript uniformInt/makeBoundedInt) ===
//
// The TypeScript repair path draws from a 1024-byte uniform pool refilled
// from the seeded stream on demand. The pool, the little-endian u32
// assembly, and the Lemire rejection loop below reproduce that byte
// consumption exactly, so joint-redraw picks agree with TypeScript.
struct UniformPool {
    buf: [u8; 1024],
    pos: usize,
}

impl UniformPool {
    fn new() -> Self {
        Self {
            buf: [0; 1024],
            pos: 1024,
        }
    }
    fn next_u32(&mut self, rng: &mut SplitMix32) -> u32 {
        if self.pos + 4 > 1024 {
            rng.fill_bytes(&mut self.buf);
            self.pos = 0;
        }
        let v = u32::from_le_bytes([
            self.buf[self.pos],
            self.buf[self.pos + 1],
            self.buf[self.pos + 2],
            self.buf[self.pos + 3],
        ]);
        self.pos += 4;
        v
    }
    fn bounded(&mut self, rng: &mut SplitMix32, bound: u64) -> u64 {
        assert!(bound >= 1);
        if bound == 1 {
            return 0;
        }
        let limit = (0x1_0000_0000u64 / bound) * bound;
        loop {
            let v = self.next_u32(rng) as u64;
            if v < limit {
                return v % bound;
            }
        }
    }
}

// A bounded view of one field: n equally likely values, an validity check,
// and an index-to-value pick. Mirrors TypeScript boundedSpec: fixed,
// timestamp, counter, and monotonic fields are never bounded; an allowed
// list is intersected with [min, max]; otherwise a [min, max] range with
// n = hi - lo + 1 is used.
struct BoundedSpec<'a> {
    field: &'a Field,
    n: u64,
    pick: Box<dyn Fn(u64) -> u64 + 'a>,
    ok: Box<dyn Fn(u64) -> bool + 'a>,
}

fn bounded_spec(f: &Field) -> Option<BoundedSpec<'_>> {
    let c = f.constraint.as_ref()?;
    if c.monotonic {
        return None;
    }
    match f.ftype {
        FieldType::Fixed(_) | FieldType::TimestampMs | FieldType::Counter => return None,
        _ => {}
    }
    let space: u64 = 1u64 << f.length;
    if let Some(allowed) = &c.allowed {
        if allowed.is_empty() {
            return None;
        }
        let lo = c.min.unwrap_or(0);
        let hi = c.max.unwrap_or(space - 1);
        let eff: Vec<u64> = allowed
            .iter()
            .map(|&a| a as u64)
            .filter(|&a| a >= lo && a <= hi)
            .collect();
        if eff.is_empty() || eff.len() as u64 > 0xffff_ffff {
            return None;
        }
        let n = eff.len() as u64;
        let eff_pick = eff.clone();
        return Some(BoundedSpec {
            field: f,
            n,
            pick: Box::new(move |index| eff_pick[index as usize]),
            ok: Box::new(move |value| eff.contains(&value)),
        });
    }
    if c.min.is_some() || c.max.is_some() {
        let lo = c.min.unwrap_or(0);
        let hi = c.max.unwrap_or(space - 1).min(space - 1);
        if hi < lo || hi - lo + 1 > 0xffff_ffff {
            return None;
        }
        let n = hi - lo + 1;
        return Some(BoundedSpec {
            field: f,
            n,
            pick: Box::new(move |index| lo + index),
            ok: Box::new(move |value| value >= lo && value <= hi),
        });
    }
    None
}
//
// The `mutate` argument enables a negative control: it deliberately breaks
// the repair or counter semantics so the comparison against the committed
// vectors must fail. A check that cannot fail when the semantics change
// proves nothing, so the control runs in the same pass.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mutation {
    None,
    /// Break the index-modulo allowed-set repair.
    Repair,
    /// Break the monotonic counter increment.
    Counter,
}

#[allow(
    clippy::too_many_arguments,
    reason = "harness mirrors the TS repair signature field-for-field"
)]
fn repair_constraints(
    buf: &mut [u8; 16],
    fields: &[Field],
    counters: &mut HashMap<String, u64>,
    layout_name: &str,
    now: u64,
    mutate: Mutation,
    rng: &mut SplitMix32,
    upool: &mut UniformPool,
) {
    // Bounded groups (matches TypeScript packBounded): adjacent fields with
    // bounded specs whose combined outcome space fits in 2^32 are repaired
    // with one joint uniform redraw instead of per-field rejection.
    let mut groups: Vec<Vec<BoundedSpec>> = Vec::new();
    let mut current: Vec<BoundedSpec> = Vec::new();
    let mut prod: u64 = 1;
    let mut grouped: Vec<*const Field> = Vec::new();
    for f in fields {
        match bounded_spec(f) {
            None => {
                if !current.is_empty() {
                    groups.push(std::mem::take(&mut current));
                    prod = 1;
                }
            }
            Some(spec) => {
                if !current.is_empty() {
                    let prev = current.last().unwrap().field;
                    if f.start != prev.start + prev.length
                        || prod.saturating_mul(spec.n) > 0xffff_ffff
                    {
                        groups.push(std::mem::take(&mut current));
                        prod = 1;
                    }
                }
                prod = prod.saturating_mul(spec.n);
                grouped.push(spec.field as *const Field);
                current.push(spec);
            }
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }

    for group in &groups {
        let bad: Vec<&BoundedSpec> = group
            .iter()
            .filter(|spec| !(spec.ok)(read_bits(buf, spec.field.start, spec.field.length)))
            .collect();
        if bad.is_empty() {
            continue;
        }
        // Decode order matches TypeScript (group order, no re-sorting).
        let total: u64 = bad.iter().map(|spec| spec.n).product();
        let mut joint = upool.bounded(rng, total);
        for spec in &bad {
            let mut index = joint % spec.n;
            joint /= spec.n;
            if mutate == Mutation::Repair {
                index = (index + 1) % spec.n;
            }
            write_bits(buf, spec.field.start, spec.field.length, (spec.pick)(index));
        }
    }

    for f in fields {
        if grouped.contains(&(f as *const Field)) {
            continue;
        }
        let c = match &f.constraint {
            Some(c) => c,
            None => continue,
        };
        let raw = read_bits(buf, f.start, f.length);
        let mut v = raw;
        let mut changed = false;

        // allowed: joint-redraw fallback for specs too wide to pack —
        // only pick when v not already valid.
        if let Some(allowed) = &c.allowed
            && !allowed.is_empty()
            && !allowed.iter().any(|&a| a as u64 == v)
        {
            let mut index = upool.bounded(rng, allowed.len() as u64);
            if mutate == Mutation::Repair {
                index = (index + 1) % allowed.len() as u64;
            }
            v = allowed[index as usize] as u64;
            changed = true;
        }

        // min/max: clamp
        if let Some(min) = c.min
            && v < min
        {
            v = min;
            changed = true;
        }
        if let Some(max) = c.max
            && v > max
        {
            v = max;
            changed = true;
        }

        let _ = now;

        // monotonic: global incrementing counter (RFC 9562 §6.2).
        // First use seeds from the CSPRNG draw (v % reseed_range);
        // each subsequent UUID increments; an exhausted run reseeds
        // (only with a strictly larger timestamp — unreachable in
        // the frozen-clock golden model within POOL_SIZE entries).
        if c.monotonic {
            let key = format!("{}:{}", layout_name, f.name);
            let field_range = 1u64 << f.length;
            let reseed_range = 1u64 << (f.length - 1); // guardBits = 1

            let next = match counters.get(&key).copied() {
                None => v % reseed_range,
                Some(ctr) if ctr >= field_range - 1 => v % reseed_range,
                Some(ctr) => match mutate {
                    Mutation::Counter => ctr % field_range,
                    _ => (ctr + 1) % field_range,
                },
            };
            counters.insert(key, next);
            v = next;
            changed = true;
        }

        let _ = raw;

        if changed {
            write_bits(buf, f.start, f.length, v);
        }
    }
}

// === Layout definitions ===
const TIMESTAMP_MS: u64 = 1_700_000_000_000;

fn generate_batch(
    rng: &mut SplitMix32,
    fields: &[Field],
    layout_name: &str,
    counters: &mut HashMap<String, u64>,
    count: usize,
    mutate: Mutation,
) -> Vec<String> {
    const STRUCT_ENTRY: usize = 34;
    const POOL_SIZE: usize = 1024;
    let pool_bytes = STRUCT_ENTRY * POOL_SIZE;

    let mut pool = vec![0u8; pool_bytes];
    rng.fill_bytes(&mut pool);

    // Separate from `counters`: mirrors _poolMonoTick vs _counterStates.
    let mut pool_mono: HashMap<String, u64> = HashMap::new();

    // Fresh per layout emit, mirrors TypeScript resetSeededState.
    let mut upool = UniformPool::new();

    let mut strings = Vec::with_capacity(POOL_SIZE);
    for n in 0..POOL_SIZE {
        let off = n * STRUCT_ENTRY;
        let mut buf = [0u8; 16];
        buf.copy_from_slice(&pool[off..off + 16]);

        // applyStructuredFields (algo.ts:618-632): ONLY fixed and timestamp-*
        // are written. counter / shard / node / random keep raw pool bytes.
        for f in fields {
            match f.ftype {
                FieldType::TimestampMs => {
                    let m = if f.length < 64 { 1u64 << f.length } else { 0 };
                    let val = if m > 0 {
                        TIMESTAMP_MS % m
                    } else {
                        TIMESTAMP_MS
                    };
                    write_bits(&mut buf, f.start, f.length, val);
                }
                FieldType::Fixed(value) => {
                    write_bits(&mut buf, f.start, f.length, value);
                }
                _ => {}
            }
        }

        // Pool-level monotonic pass (algo.ts refillSingleParentPool).
        // This runs BEFORE repairConstraints and uses a SEPARATE
        // state map (_poolMonoTick), so the counter is advanced
        // twice per UUID; the repair pass writes last, but this
        // pass determines the value repair reads at first init.
        // Both maps advance identically (§6.2 global increment),
        // so the double advance converges on the TypeScript value.
        for f in fields {
            let is_mono = f.constraint.as_ref().map(|c| c.monotonic).unwrap_or(false);
            if !is_mono {
                continue;
            }
            let key = format!("{}:{}", layout_name, f.name);
            let field_range = 1u64 << f.length;
            let reseed_range = 1u64 << (f.length - 1);
            let v = read_bits(&buf, f.start, f.length);

            let out = match pool_mono.get(&key).copied() {
                None => v % reseed_range,
                Some(ctr) if ctr >= field_range - 1 => v % reseed_range,
                Some(ctr) => (ctr + 1) % field_range,
            };
            pool_mono.insert(key, out);
            write_bits(&mut buf, f.start, f.length, out);
        }

        force_version_variant(&mut buf);
        repair_constraints(
            &mut buf,
            fields,
            counters,
            layout_name,
            TIMESTAMP_MS,
            mutate,
            rng,
            &mut upool,
        );
        strings.push(to_uuid_string(&buf));
    }
    strings.truncate(count);
    strings
}

// === Layout definitions ===
fn dbkey_layout() -> Vec<Field> {
    vec![
        Field {
            name: "timestamp".into(),
            start: 0,
            length: 48,
            ftype: FieldType::TimestampMs,
            constraint: None,
        },
        Field {
            name: "shard".into(),
            start: 52,
            length: 8,
            ftype: FieldType::Shard,
            constraint: Some(Constraint {
                allowed: Some(vec![1, 2, 3, 4, 5]),
                ..Default::default()
            }),
        },
        Field {
            name: "counter".into(),
            start: 66,
            length: 16,
            ftype: FieldType::Counter,
            constraint: Some(Constraint {
                monotonic: true,
                ..Default::default()
            }),
        },
    ]
}

fn multitenant_layout() -> Vec<Field> {
    vec![
        Field {
            name: "tenant".into(),
            start: 0,
            length: 12,
            ftype: FieldType::Shard,
            constraint: Some(Constraint {
                allowed: Some(vec![1, 2, 3, 4, 5, 6, 7, 8]),
                ..Default::default()
            }),
        },
        Field {
            name: "region".into(),
            start: 52,
            length: 8,
            ftype: FieldType::Shard,
            constraint: Some(Constraint {
                allowed: Some(vec![1, 2, 3, 4]),
                ..Default::default()
            }),
        },
    ]
}

fn eventsourcing_layout() -> Vec<Field> {
    vec![
        Field {
            name: "stream".into(),
            start: 0,
            length: 16,
            ftype: FieldType::Node,
            constraint: None,
        },
        Field {
            name: "seq".into(),
            start: 66,
            length: 24,
            ftype: FieldType::Counter,
            constraint: Some(Constraint {
                monotonic: true,
                ..Default::default()
            }),
        },
    ]
}

// The conformance layout covers the constraint kinds the three shipped
// layouts do not declare: a range constraint (joint uniform redraw, like
// every other bounded field) and a fixed field (a constant written at
// composition time).
fn conformance_layout() -> Vec<Field> {
    vec![
        Field {
            name: "window".into(),
            start: 0,
            length: 12,
            ftype: FieldType::Shard,
            constraint: Some(Constraint {
                min: Some(100),
                max: Some(4999),
                ..Default::default()
            }),
        },
        Field {
            name: "kind".into(),
            start: 12,
            length: 4,
            ftype: FieldType::Fixed(9),
            constraint: None,
        },
        Field {
            name: "wide".into(),
            start: 66,
            length: 40,
            ftype: FieldType::Shard,
            constraint: None,
        },
    ]
}

const SEED0: u32 = 0xdeadbeef;
const SEED1: u32 = 0x4f15f00d;
const N: usize = 1000;
/// Compare the Rust output against the committed vectors for one layout.
/// Returns the number of mismatching lines.
fn compare(golden_dir: &Path, label: &str, layout: &[Field], mutate: Mutation) -> usize {
    let ts_path = golden_dir.join(format!("{}.txt", label));
    let content_ts = fs::read_to_string(&ts_path).unwrap_or_else(|_| {
        panic!(
            "missing golden/{}.txt — run `bun run src/scripts/export-golden.ts` first",
            label
        )
    });
    let ts_lines: Vec<&str> = content_ts.lines().collect();

    let mut rng = SplitMix32::new(SEED0, SEED1);
    let mut counters = HashMap::new();
    let rust_uuids = generate_batch(&mut rng, layout, label, &mut counters, N, mutate);

    let mut diff_count = 0;
    for i in 0..N {
        if rust_uuids[i] != ts_lines[i] {
            if diff_count < 5 {
                eprintln!(
                    "  mismatch [{}] line {}: Rust={}, TS={}",
                    label,
                    i + 1,
                    rust_uuids[i],
                    ts_lines[i]
                );
            }
            diff_count += 1;
        }
    }
    diff_count
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let golden_dir = manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("golden");

    eprintln!("=== Rust golden-vector check ===");
    eprintln!(
        "seed: ({:#x}, {:#x}), n={}, fixed-time={}",
        SEED0, SEED1, N, TIMESTAMP_MS
    );
    eprintln!("rustc: {}", env!("RUSTC_VERSION"));

    let entries = [
        ("dbkey-single-parent", dbkey_layout()),
        ("multitenant-single-parent", multitenant_layout()),
        ("eventsourcing-single-parent", eventsourcing_layout()),
        ("conformance-single-parent", conformance_layout()),
    ];

    let mut all_pass = true;
    for (label, layout) in &entries {
        let diff_count = compare(&golden_dir, label, layout, Mutation::None);
        let status = if diff_count == 0 { "PASS" } else { "FAIL" };
        eprintln!("  {}: {} ({} mismatches)", label, status, diff_count);
        if diff_count > 0 {
            all_pass = false;
        }
    }

    // Negative controls: break the repair and counter semantics and require
    // the comparison to notice. A check that passes even when the semantics
    // it verifies are wrong is not evidence of anything.
    for (name, mutate) in [("repair", Mutation::Repair), ("counter", Mutation::Counter)] {
        let mut detected = false;
        for (label, layout) in &entries {
            let d = compare(&golden_dir, label, layout, mutate);
            if d > 0 {
                detected = true;
            }
            eprintln!("  negative control ({}, {}): {} mismatches", name, label, d);
        }
        if detected {
            eprintln!("  negative control ({}): DETECTED", name);
        } else {
            eprintln!("  negative control ({}): NOT DETECTED", name);
            all_pass = false;
        }
    }

    if all_pass {
        eprintln!("=== RESULT: ALL PASS ===");
        println!("ALL_PASS");
    } else {
        eprintln!("=== RESULT: FAIL ===");
        std::process::exit(1);
    }
    Ok(())
}
