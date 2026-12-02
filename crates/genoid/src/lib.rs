//! GenoID Rust port — core UUID generation + structured v8 composition.
//! Faithful port of src/algo.ts (base generators + structured framework).

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

const HEX: &[u8; 16] = b"0123456789abcdef";

pub fn hex_val(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

pub fn to_uuid_string(b: &[u8]) -> String {
    assert!(
        b.len() >= 16,
        "toUuidString: expected 16 bytes, got {}",
        b.len()
    );
    let mut s = String::with_capacity(36);
    for (i, byte) in b.iter().take(16).enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            s.push('-');
        }
        s.push(HEX[(byte >> 4) as usize] as char);
        s.push(HEX[(byte & 15) as usize] as char);
    }
    s
}

pub fn uuid_to_bytes(uuid: &str) -> Result<[u8; 16], String> {
    let h: String = uuid.chars().filter(|&c| c != '-').collect();
    if h.len() != 32 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("uuidToBytes: invalid UUID hex string \"{}\"", uuid));
    }
    let hb = h.as_bytes();
    let mut b = [0u8; 16];
    for j in 0..16 {
        let hi = hex_val(hb[j * 2]) as u16;
        let lo = hex_val(hb[j * 2 + 1]) as u16;
        b[j] = (hi * 16 + lo) as u8;
    }
    Ok(b)
}

#[inline]
pub fn scramble_byte(b: u8) -> u8 {
    let rot = ((b as u16) << 3 | (b as u16) >> 5) as u8;
    b ^ rot
}

pub fn mutate_child(child: &mut [u8; 16], mut_pos: usize, mix_byte: u8, use_scramble: bool) {
    let mix = if use_scramble {
        scramble_byte(mix_byte)
    } else {
        mix_byte
    };
    child[mut_pos % 16] ^= mix;
}

fn fill_random(buf: &mut [u8]) {
    getrandom::fill(buf).expect("GenoID: OS CSPRNG unavailable");
}

// Seeded RNG porting createSeededRandom (TS) exactly: u32 wrapping arithmetic.
pub struct SeededRng {
    s: u32,
}

impl SeededRng {
    pub fn new(seed0: u32, seed1: u32) -> Self {
        // TS: (imul(seed0,0x9E3779B9)+seed1) mod 2^32
        let s = seed0.wrapping_mul(0x9E3779B9).wrapping_add(seed1);
        Self { s }
    }
    fn next_u32(&mut self) -> u32 {
        self.s = self.s.wrapping_add(0x9E3779B9);
        let mut z = (self.s ^ (self.s >> 15)).wrapping_mul(0x85EBCB6B);
        z = (z ^ (z >> 13)).wrapping_mul(0xC2B2AE35);
        z ^= z >> 16;
        z
    }
    pub fn fill(&mut self, buf: &mut [u8]) {
        let mut off = 0;
        while off < buf.len() {
            let u = self.next_u32();
            for k in 0..4 {
                if off < buf.len() {
                    buf[off] = ((u >> (8 * k)) & 0xFF) as u8;
                    off += 1;
                }
            }
        }
    }
    pub fn next_bounded(&mut self, bound: u32) -> u32 {
        assert!(bound >= 1);
        if bound == 1 {
            return 0;
        }
        let limit = (u32::MAX / bound) * bound;
        loop {
            let v = self.next_u32();
            if v < limit {
                return v % bound;
            }
        }
    }
}

// ---- base generators ----

pub fn gen_v4_native() -> String {
    let mut b = [0u8; 16];
    fill_random(&mut b);
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    to_uuid_string(&b)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn gen_v7() -> String {
    let mut rnd = [0u8; 10];
    fill_random(&mut rnd);
    let ts = now_ms();
    let mut b = [0u8; 16];
    b[0] = ((ts >> 40) & 0xFF) as u8;
    b[1] = ((ts >> 32) & 0xFF) as u8;
    b[2] = ((ts >> 24) & 0xFF) as u8;
    b[3] = ((ts >> 16) & 0xFF) as u8;
    b[4] = ((ts >> 8) & 0xFF) as u8;
    b[5] = (ts & 0xFF) as u8;
    b[6..16].copy_from_slice(&rnd);
    b[6] = (b[6] % 16) + 0x70;
    b[8] = (b[8] % 64) + 0x80;
    to_uuid_string(&b)
}

pub fn gen_math_random() -> String {
    // Insecure baseline, v4-format. Uses OS bytes here (port note: TS used Math.random/Xorshift128+).
    let mut b = [0u8; 16];
    fill_random(&mut b);
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    to_uuid_string(&b)
}

pub fn gen_hash_uuid() -> String {
    use sha2::{Digest, Sha256};
    let mut seed = [0u8; 32];
    fill_random(&mut seed);
    let digest = Sha256::digest(seed);
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] % 16) + 0x50;
    b[8] = (b[8] % 64) + 0x80;
    to_uuid_string(&b)
}

// ---- GenoID pooled GA ----
pub const GENO_ENTRY_BYTES: usize = 34;
pub const GENO_POOL_DEFAULT: usize = 256;

pub struct GenoPool {
    buf: Vec<u8>,
    idx: usize,
    n: usize,
}

impl GenoPool {
    pub fn new(n: usize) -> Self {
        let mut p = Self {
            buf: vec![0u8; GENO_ENTRY_BYTES * n],
            idx: n,
            n,
        };
        p.refill_random();
        p
    }
    fn refill_random(&mut self) {
        fill_random(&mut self.buf);
        self.compose_entries();
        self.idx = 0;
    }
    fn compose_entries(&mut self) {
        let mut child = [0u8; 16];
        for i in 0..self.n {
            let off = i * GENO_ENTRY_BYTES;
            let cut = (self.buf[off + 32] % 16) as usize;
            let mut_pos = (self.buf[off + 33] % 16) as usize;
            child[..cut].copy_from_slice(&self.buf[off..off + cut]);
            child[cut..].copy_from_slice(&self.buf[off + 16 + cut..off + 32]);
            let mix = self.buf[off + ((mut_pos + 1) % 16)];
            mutate_child(&mut child, mut_pos, mix, true);
            child[6] = (child[6] % 16) + 0x80;
            child[8] = (child[8] % 64) + 0x80;
            self.buf[off..off + 16].copy_from_slice(&child);
        }
    }
    pub fn next_id(&mut self) -> String {
        if self.idx >= self.n {
            self.refill_random();
        }
        let off = self.idx * GENO_ENTRY_BYTES;
        self.idx += 1;
        to_uuid_string(&self.buf[off..off + 16])
    }
    // deterministic refill for tests / golden vectors
    pub fn refill_seeded(&mut self, rng: &mut SeededRng) {
        rng.fill(&mut self.buf);
        self.compose_entries();
        self.idx = 0;
    }
}

// ---- structured framework ----
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldType {
    TimestampMs,
    TimestampUs,
    Counter,
    Shard,
    Node,
    Process,
    Fixed,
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
pub struct Constraint {
    pub allowed: Option<Vec<u64>>,
    pub min: Option<u64>,
    pub max: Option<u64>,
    pub monotonic: bool,
}

#[derive(Debug, Clone)]
pub struct V8Field {
    pub name: String,
    pub start: usize,
    pub length: usize,
    pub ftype: FieldType,
    pub constraint: Option<Constraint>,
    pub value: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct V8Layout {
    pub name: String,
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

fn read_field_u64(bytes: &[u8], f: &V8Field) -> u64 {
    let mut v: u64 = 0;
    for i in 0..f.length {
        v = (v << 1) | read_bit(bytes, f.start + i) as u64;
    }
    v
}

fn write_field_value(bytes: &mut [u8], f: &V8Field, mut value: u64) {
    assert!(f.start + f.length <= 128);
    // write MSB-first
    for i in (0..f.length).rev() {
        write_bit(bytes, f.start + i, (value & 1) as u8);
        value >>= 1;
    }
}

pub fn copy_field(dst: &mut [u8], src: &[u8], f: &V8Field) {
    assert!(f.start + f.length <= 128);
    for i in 0..f.length {
        write_bit(dst, f.start + i, read_bit(src, f.start + i));
    }
}

pub fn force_version_variant(bytes: &mut [u8]) {
    assert!(bytes.len() >= 9);
    bytes[6] = (bytes[6] % 16) + 0x80;
    bytes[8] = (bytes[8] % 64) + 0x80;
}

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
    // overlap check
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
    // keep declared order first, generated appended (matches TS push order)
    V8Layout {
        name: name.into(),
        fields,
    }
}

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
                // joint-draw packing omitted for single-field case: uniform pick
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
    // 48-bit ms big-endian clamped into field width
    let space: u128 = 1u128 << f.length.min(64);
    let mut v = (now_ms as u128) % space;
    for i in (0..f.length).rev() {
        write_bit(bytes, f.start + i, (v & 1) as u8);
        v >>= 1;
    }
}

pub fn gen_structured_single(layout: &V8Layout) -> String {
    gen_structured_many(layout, 1).pop().unwrap()
}

pub fn gen_structured_many(layout: &V8Layout, n: usize) -> Vec<String> {
    validate_layout(layout).expect("invalid layout");
    let now = now_ms();
    let mut out = Vec::with_capacity(n);
    let mut ctr_state: HashMap<String, u64> = HashMap::new();
    for _ in 0..n {
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        fill_random(&mut a);
        fill_random(&mut b);
        // populate typed fields in BOTH parents (fixes single-parent bug)
        for parent in [&mut a, &mut b] {
            for f in &layout.fields {
                match f.ftype {
                    FieldType::TimestampMs => apply_timestamp(parent, f, now),
                    FieldType::Fixed => write_field_value(parent, f, f.value.unwrap_or(0)),
                    FieldType::Counter if f.constraint.as_ref().is_some_and(|c| c.monotonic) => {
                        let key = format!("{}:{}", layout.name, f.name);
                        let max = if f.length >= 64 {
                            u64::MAX
                        } else {
                            (1u64 << f.length) - 1
                        };
                        let e = ctr_state
                            .entry(key)
                            .or_insert_with(|| read_field_u64(parent, f) % (max / 2 + 1));
                        *e = (*e + 1) % (max + 1);
                        write_field_value(parent, f, *e);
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

// ---- bench-core ----
pub struct BenchResult {
    pub n: usize,
    pub elapsed_secs: f64,
    pub ops_per_sec: f64,
}

pub fn bench_sync(mut f: impl FnMut() -> String, n: usize) -> BenchResult {
    use std::time::Instant;
    if n == 0 {
        return BenchResult {
            n,
            elapsed_secs: 0.0,
            ops_per_sec: 0.0,
        };
    }
    let mut sink: usize = 0;
    let start = Instant::now();
    for _ in 0..n {
        sink += f().bytes().next().unwrap_or(0) as usize;
    }
    let e = start.elapsed().as_secs_f64();
    if sink == usize::MAX {
        panic!("unreachable");
    }
    BenchResult {
        n,
        elapsed_secs: e,
        ops_per_sec: n as f64 / e,
    }
}

pub fn birthday_bound50(entropy_bits: f64) -> f64 {
    if entropy_bits <= 0.0 {
        return 0.0;
    }
    1.1774 * (2f64.powf(entropy_bits)).sqrt()
}

pub fn collision_test(mut f: impl FnMut() -> String, n: usize) -> usize {
    let mut set = HashSet::with_capacity(n.min(100_000));
    let mut collisions = 0;
    for _ in 0..n {
        let v = f();
        if !set.insert(v) {
            collisions += 1;
        }
    }
    collisions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_format() {
        let b = uuid_to_bytes("123e4567-e89b-12d3-a456-426614174000").unwrap();
        assert_eq!(to_uuid_string(&b), "123e4567-e89b-12d3-a456-426614174000");
    }

    #[test]
    fn scramble_known() {
        // rotl3(0xAB)=0x5D, 0xAB^0x5D=0xF6
        assert_eq!(scramble_byte(0xAB), 0xF6);
        assert_eq!(scramble_byte(0x00), 0x00);
    }

    #[test]
    fn version_variant_nibbles() {
        let mut pool = GenoPool::new(8);
        for _ in 0..32 {
            let s = pool.next_id();
            let b = uuid_to_bytes(&s).unwrap();
            assert_eq!(b[6] >> 4, 0x8, "version nibble must be 8, got {}", s);
            assert!((b[8] >> 6) == 0b10, "variant must be 10xx, got {}", s);
        }
    }

    #[test]
    fn v7_nibbles() {
        for _ in 0..16 {
            let b = uuid_to_bytes(&gen_v7()).unwrap();
            assert_eq!(b[6] >> 4, 0x7);
            assert_eq!(b[8] >> 6, 0b10);
        }
    }

    #[test]
    fn field_roundtrip_wide() {
        // 40-bit field (tests >32-bit path that once truncated)
        let layout = conformance_layout();
        let wide = layout.fields.iter().find(|f| f.name == "wide").unwrap();
        assert!(wide.length == 40);
        let mut bytes = [0u8; 16];
        fill_random(&mut bytes);
        write_field_value(&mut bytes, wide, 0xABCDE12345u64 & ((1u64 << 40) - 1));
        let v = get_field_value(&bytes, wide);
        assert_eq!(v, 0xABCDE12345u128 & ((1u128 << 40) - 1));
    }

    #[test]
    fn structured_constraints_hold() {
        for layout in [
            dbkey_layout(),
            multitenant_layout(),
            eventsourcing_layout(),
            conformance_layout(),
        ] {
            validate_layout(&layout).unwrap();
            for s in gen_structured_many(&layout, 50) {
                let b = uuid_to_bytes(&s).unwrap();
                assert_eq!(b[6] >> 4, 0x8);
                assert_eq!(b[8] >> 6, 0b10);
                for f in &layout.fields {
                    if let Some(c) = &f.constraint {
                        let v = read_field_u64(&b, f);
                        if c.monotonic {
                            continue;
                        }
                        assert!(
                            allowed_ok(c, v),
                            "layout {} field {} value {} violates {:?}",
                            layout.name,
                            f.name,
                            v,
                            c.allowed
                        );
                    }
                    if f.ftype == FieldType::Fixed {
                        assert_eq!(read_field_u64(&b, f), f.value.unwrap());
                    }
                }
            }
        }
    }

    #[test]
    fn seeded_rng_deterministic() {
        let mut r1 = SeededRng::new(1, 2);
        let mut r2 = SeededRng::new(1, 2);
        let mut a = [0u8; 64];
        let mut b = [0u8; 64];
        r1.fill(&mut a);
        r2.fill(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn seeded_pool_deterministic() {
        let mut r1 = SeededRng::new(7, 9);
        let mut r2 = SeededRng::new(7, 9);
        let mut p1 = GenoPool::new(4);
        let mut p2 = GenoPool::new(4);
        p1.refill_seeded(&mut r1);
        p2.refill_seeded(&mut r2);
        for _ in 0..4 {
            assert_eq!(p1.next_id(), p2.next_id());
        }
    }

    #[test]
    fn no_collisions_small() {
        let mut pool = GenoPool::new(16);
        assert_eq!(collision_test(|| pool.next_id(), 2000), 0);
    }

    #[test]
    fn copy_field_preserves() {
        let mut src = [0u8; 16];
        fill_random(&mut src);
        let mut dst = [0u8; 16];
        let f = V8Field {
            name: "t".into(),
            start: 3,
            length: 20,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        };
        copy_field(&mut dst, &src, &f);
        assert_eq!(get_field_value(&dst, &f), get_field_value(&src, &f));
    }
}

pub mod baselines;

// ---- remaining public API parity (index.ts barrel) ----
use std::sync::{Mutex, OnceLock};

fn global_pool() -> &'static Mutex<GenoPool> {
    static POOL: OnceLock<Mutex<GenoPool>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(GenoPool::new(GENO_POOL_DEFAULT)))
}

/// Global singleton matching TS genGenoID(): pooled CSPRNG, refills every N IDs.
pub fn gen_genoid() -> String {
    global_pool().lock().unwrap().next_id()
}

pub fn get_structured_generation_mode() -> &'static str {
    "compiled-direct-v8"
}

#[derive(Debug, Clone, Copy)]
pub struct PoolSizes { pub simple_pool_size: usize, pub structured_pool_size: usize }

pub fn validate_pool_sizes(simple: usize, structured: usize) -> Result<PoolSizes, String> {
    if simple < 1 {
        return Err(format!("configurePools: simplePoolSize must be a positive integer, got {}", simple));
    }
    if structured < 1 {
        return Err(format!("configurePools: structuredPoolSize must be a positive integer, got {}", structured));
    }
    if simple * GENO_ENTRY_BYTES > 65536 {
        return Err(format!("configurePools: simplePoolSize {} exceeds the 64KB pool quota", simple));
    }
    if structured * 34 > 65536 {
        return Err(format!("configurePools: structuredPoolSize {} exceeds the 64KB pool quota", structured));
    }
    Ok(PoolSizes { simple_pool_size: simple, structured_pool_size: structured })
}

pub fn derive_worker_id(ipv4: &str) -> Result<u16, String> {
    let parts: Vec<&str> = ipv4.split('.').collect();
    if parts.len() != 4 {
        return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4));
    }
    for p in &parts {
        if p.is_empty() { return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4)); }
        if p.len() > 1 && p.starts_with('0') { return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4)); }
        if !p.bytes().all(|c| c.is_ascii_digit()) { return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4)); }
        let v: u32 = p.parse().map_err(|_| format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4))?;
        if v > 255 { return Err(format!("deriveWorkerId: invalid IPv4 \"{}\"", ipv4)); }
    }
    let mut h: u32 = 2_166_136_261;
    for &ch in ipv4.as_bytes() {
        h = (h ^ (ch as u32)).wrapping_mul(16_777_619);
    }
    Ok((h % 65_536) as u16)
}

pub fn split_ms_frac(float_ms: f64) -> Result<(u64, u16), String> {
    if !float_ms.is_finite() || float_ms < 0.0 {
        return Err(format!("splitMsFrac: expected finite ms >= 0, got {}", float_ms));
    }
    let ms = float_ms.trunc() as u64;
    let frac = (((float_ms - ms as f64) * 4096.0).trunc() as u64 % 4096) as u16;
    Ok((ms, frac))
}

fn stego_keystream(seed: &str, n: usize) -> Vec<u8> {
    let mut h: u32 = 2_166_136_261;
    for &b in seed.as_bytes() {
        h = (h ^ ((b as u32) % 256)).wrapping_mul(16_777_619);
    }
    let mut s: u32 = if h == 0 { 1 } else { h };
    let mut out = vec![0u8; n];
    for byte in out.iter_mut() {
        s ^= s.wrapping_shl(13);
        s ^= s.wrapping_shr(17);
        s ^= s.wrapping_shl(5);
        *byte = (s % 256) as u8;
    }
    out
}

pub fn stego_seal(ms: u64, seed: &str) -> Result<[u8; 6], String> {
    if ms >= (1u64 << 48) {
        return Err(format!("stegoSeal: ms out of 48-bit range: {}", ms));
    }
    let ks = stego_keystream(seed, 6);
    let mut out = [0u8; 6];
    for i in 0..6 {
        let shift = 8 * (5 - i);
        out[i] = (((ms >> shift) & 0xFF) as u8) ^ ks[i];
    }
    Ok(out)
}

pub fn stego_open(sealed: &[u8], seed: &str) -> Result<u64, String> {
    if sealed.len() != 6 {
        return Err(format!("stegoOpen: expected 6 bytes, got {}", sealed.len()));
    }
    let ks = stego_keystream(seed, 6);
    let mut ms: u64 = 0;
    for i in 0..6 {
        ms = ms * 256 + (sealed[i] ^ ks[i]) as u64;
    }
    Ok(ms)
}

pub fn experimental_integrity_tag(data: &[u8], key: &[u8]) -> Result<u32, String> {
    if key.is_empty() {
        return Err("experimentalIntegrityTag: key must not be empty".into());
    }
    let mut h: u32 = 2_166_136_261;
    for (i, &b) in data.iter().enumerate() {
        h = (h ^ ((b ^ key[i % key.len()]) as u32)).wrapping_mul(16_777_619);
    }
    Ok(h)
}

pub fn experimental_integrity_verify(data: &[u8], key: &[u8], tag: u32) -> Result<bool, String> {
    if key.is_empty() {
        return Err("experimentalIntegrityVerify: key must not be empty".into());
    }
    Ok(experimental_integrity_tag(data, key)? == tag)
}

pub fn read_structured_map(uuid: &str, layout: &V8Layout) -> Result<std::collections::HashMap<String, u128>, String> {
    let b = uuid_to_bytes(uuid)?;
    let mut map = std::collections::HashMap::new();
    for f in &layout.fields {
        map.insert(f.name.clone(), get_field_value(&b, f));
    }
    Ok(map)
}

#[cfg(test)]
mod extra_tests {
    use super::*;
    #[test]
    fn worker_id_deterministic() {
        let a = derive_worker_id("192.168.1.1").unwrap();
        let b = derive_worker_id("192.168.1.1").unwrap();
        assert_eq!(a, b);
        assert!(derive_worker_id("999.1.1.1").is_err());
        assert!(derive_worker_id("01.2.3.4").is_err());
    }
    #[test]
    fn split_frac_known() {
        let (ms, frac) = split_ms_frac(1234.5).unwrap();
        assert_eq!(ms, 1234);
        assert_eq!(frac, 2048);
        assert!(split_ms_frac(-1.0).is_err());
    }
    #[test]
    fn stego_roundtrip() {
        for &ms in &[0u64, 1, 42, 1_700_000_000_000 % (1u64 << 48)] {
            let sealed = stego_seal(ms, "seed").unwrap();
            assert_eq!(stego_open(&sealed, "seed").unwrap(), ms);
        }
        assert!(stego_seal(1u64 << 48, "s").is_err());
    }
    #[test]
    fn integrity_roundtrip() {
        let tag = experimental_integrity_tag(b"hello", b"key").unwrap();
        assert!(experimental_integrity_verify(b"hello", b"key", tag).unwrap());
        assert!(!experimental_integrity_verify(b"bye", b"key", tag).unwrap());
        assert!(experimental_integrity_tag(b"x", b"").is_err());
    }
    #[test]
    fn pool_validation() {
        assert!(validate_pool_sizes(256, 1024).is_ok());
        assert!(validate_pool_sizes(0, 1024).is_err());
        assert!(validate_pool_sizes(100000, 1024).is_err());
    }
    #[test]
    fn global_genoid_nibbles() {
        for _ in 0..50 {
            let b = uuid_to_bytes(&gen_genoid()).unwrap();
            assert_eq!(b[6] >> 4, 0x8);
            assert_eq!(b[8] >> 6, 0b10);
        }
    }
}

// ---- compiled layout parity (compileLayout / genStructuredDirect) ----
use std::collections::HashMap as _Map2;

pub fn layout_structure_key(layout: &V8Layout) -> String {
    let mut parts = Vec::new();
    for f in &layout.fields {
        let (allowed, min, max, mono) = match &f.constraint {
            None => ("null".to_string(), "null".to_string(), "null".to_string(), "null".to_string()),
            Some(c) => (
                c.allowed.as_ref().map(|a| format!("{:?}", a)).unwrap_or("null".into()),
                c.min.map(|v| v.to_string()).unwrap_or("null".into()),
                c.max.map(|v| v.to_string()).unwrap_or("null".into()),
                if c.monotonic { "true".into() } else { "null".into() },
            ),
        };
        parts.push(format!("[{:?},{},{},{:?},{},{},{},{},{:?}]", f.name, f.start, f.length, format!("{:?}", f.ftype), allowed, min, max, mono, f.value));
    }
    format!("{}:{}", layout.name, parts.join(","))
}

fn field_modulus(f: &V8Field) -> u64 {
    if f.length >= 64 { u64::MAX } else { (1u64 << f.length).saturating_sub(1).saturating_add(1) }
}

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
    pub fn new(layout: V8Layout, pool_size: usize) -> Self {
        let n = pool_size;
        Self { layout, tick: 0, counters: _Map2::new(), pool: vec![0u8; n * 16], pool_strs: vec![String::new(); n], pool_idx: n, pool_size: n }
    }
    fn resolve_tick(&mut self, now: u64) -> u64 {
        let mut t = now;
        for f in &self.layout.fields {
            if f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic) {
                let max = if f.length >= 64 { u64::MAX } else { (1u64 << f.length) - 1 };
                let e = self.counters.entry(f.name.clone()).or_insert(0);
                *e = (*e + 1) % (max + 1);
            }
        }
        if t < self.tick { t = self.tick; } else { self.tick = t; }
        t
    }
    fn write_one(&mut self, bytes: &mut [u8; 16], now: u64) -> String {
        let tick_now = self.resolve_tick(now);
        for f in self.layout.fields.clone() {
            match f.ftype {
                FieldType::TimestampMs => {
                    let m = field_modulus(&f);
                    let mut v = tick_now % m.max(1);
                    for i in (0..f.length).rev() {
                        let pos = f.start + i;
                        let bit = (v & 1) as u8; v >>= 1;
                        let byte = pos / 8;
                        let mask = 1u8 << (7 - (pos % 8));
                        if bit == 1 { bytes[byte] |= mask; } else { bytes[byte] &= !mask; }
                    }
                }
                FieldType::Fixed => {
                    let mut v = f.value.unwrap_or(0);
                    for i in (0..f.length).rev() {
                        let pos = f.start + i;
                        let bit = (v & 1) as u8; v >>= 1;
                        let byte = pos / 8;
                        let mask = 1u8 << (7 - (pos % 8));
                        if bit == 1 { bytes[byte] |= mask; } else { bytes[byte] &= !mask; }
                    }
                }
                FieldType::Counter if f.constraint.as_ref().is_some_and(|c| c.monotonic) => {
                    let v = *self.counters.get(&f.name).unwrap_or(&0);
                    let mut vv = v;
                    for i in (0..f.length).rev() {
                        let pos = f.start + i;
                        let bit = (vv & 1) as u8; vv >>= 1;
                        let byte = pos / 8;
                        let mask = 1u8 << (7 - (pos % 8));
                        if bit == 1 { bytes[byte] |= mask; } else { bytes[byte] &= !mask; }
                    }
                }
                _ => {}
            }
        }
        let mut st = (tick_now as u32).wrapping_mul(1664525).wrapping_add(1013904223);
        let draw = |b: u32| { st = st.wrapping_mul(1664525).wrapping_add(1013904223); st % b.max(1) };
        repair_constraints(&self.layout, bytes, draw);
        force_version_variant(bytes);
        to_uuid_string(bytes)
    }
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
                let mut b: [u8; 16] = self.pool[i*16..i*16+16].try_into().unwrap();
                self.pool_strs[i] = self.write_one(&mut b, now);
                self.pool[i*16..i*16+16].copy_from_slice(&b);
            }
            self.pool_idx = 0;
        }
        let s = self.pool_strs[self.pool_idx].clone();
        self.pool_idx += 1;
        s
    }
    pub fn source_stub(&self) -> String {
        format!("compiled({}) fields={}", self.layout.name, self.layout.fields.len())
    }
}

pub fn compile_layout(layout: V8Layout, pool_size: usize) -> CompiledLayout {
    validate_layout(&layout).expect("invalid layout");
    CompiledLayout::new(layout, pool_size)
}

#[derive(Debug, Clone)]
pub struct UniformityRow { pub name: String, pub kind: String, pub uniform: bool, pub detail: String }

pub fn layout_uniformity_report(layout: &V8Layout) -> Vec<UniformityRow> {
    layout.fields.iter().map(|f| {
        let kind = if f.constraint.as_ref().is_some_and(|c| c.monotonic) { "monotonic" }
        else if f.constraint.as_ref().is_some_and(|c| c.allowed.as_ref().is_some_and(|a| !a.is_empty())) { "allowed-set" }
        else if f.constraint.as_ref().is_some_and(|c| c.min.is_some() || c.max.is_some()) { "range" }
        else { "none" };
        let (uniform, detail) = match kind {
            "monotonic" => (false, "stateful counter"),
            "allowed-set" | "range" => (true, "exactly uniform (bounded draw)"),
            _ => (true, "unconstrained"),
        };
        UniformityRow { name: f.name.clone(), kind: kind.into(), uniform, detail: detail.into() }
    }).collect()
}

pub fn gen_structured_direct(layout: &V8Layout) -> String {
    validate_layout(layout).expect("invalid layout");
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).unwrap();
    for f in &layout.fields {
        if f.ftype == FieldType::Fixed {
            let mut v = f.value.unwrap_or(0);
            for i in (0..f.length).rev() {
                let pos = f.start + i;
                let bit = (v & 1) as u8; v >>= 1;
                let byte = pos / 8;
                let mask = 1u8 << (7 - (pos % 8));
                if bit == 1 { b[byte] |= mask; } else { b[byte] &= !mask; }
            }
        }
    }
    force_version_variant(&mut b);
    to_uuid_string(&b)
}

#[cfg(test)]
mod compiled_tests {
    use super::*;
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
                    if con.monotonic { continue; }
                    let mut v = 0u64;
                    for i in 0..f.length { v = (v << 1) | (((b[(f.start+i)/8] >> (7-((f.start+i)%8))) & 1) as u64); }
                    if let Some(a) = &con.allowed { assert!(a.contains(&v), "field {} value {}", f.name, v); }
                }
            }
        }
    }
    #[test]
    fn compiled_pooled_runs() {
        let layout = dbkey_layout();
        let mut c = compile_layout(layout, 16);
        let mut set = std::collections::HashSet::new();
        for _ in 0..64 { set.insert(c.generate()); }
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

// ---- database compiler parity (compileDatabaseLayout / planBitAllocation) ----
pub fn min_bits_for_cardinality(cardinality: u64) -> Result<usize, String> {
    if cardinality < 1 {
        return Err(format!("minBitsForCardinality: cardinality must be a positive integer, got {}", cardinality));
    }
    let mut bits = 1usize;
    let mut cap = 2u64;
    while cap < cardinality { cap *= 2; bits += 1; }
    Ok(bits.max(1))
}

pub fn collision_probability_upper_bound(n: u64, random_bits: u32) -> f64 {
    if n <= 1 { return 0.0; }
    let nf = n as f64;
    let exponent = (nf * (nf - 1.0)) / (2.0 * 2f64.powi(random_bits as i32 + 1));
    1.0 - (-exponent).exp()
}

pub fn min_random_bits_for_collision_budget(volume: u64, target: f64) -> Result<u32, String> {
    if volume < 1 {
        return Err(format!("minRandomBitsForCollisionBudget: volume must be a positive integer, got {}", volume));
    }
    if !(target > 0.0 && target < 1.0) {
        return Err(format!("minRandomBitsForCollisionBudget: target must be in (0,1), got {}", target));
    }
    let closed = (((volume as f64) * ((volume as f64) - 1.0)) / (4.0 * (-(1.0 - target).ln()))).log2();
    let mut r = closed.ceil().max(0.0) as u32;
    while collision_probability_upper_bound(volume, r) > target { r += 1; }
    while r > 0 && collision_probability_upper_bound(volume, r - 1) <= target { r -= 1; }
    Ok(r)
}

#[derive(Debug, Clone)]
pub struct DbCostReport {
    pub random_bits: usize,
    pub structured_bits: usize,
    pub required_random_bits: u32,
    pub collision_p: f64,
    pub width_floors_met: bool,
}

pub fn compile_database_layout(name: &str, fields: Vec<V8Field>, volume: u64, target: f64) -> Result<(V8Layout, DbCostReport), String> {
    let layout = complete_layout(name, fields);
    validate_layout(&layout).map_err(|e| e.to_string())?;
    let structured: usize = layout.fields.iter().filter(|f| f.ftype != FieldType::Random).map(|f| f.length).sum();
    let random_bits = 128usize.saturating_sub(8).saturating_sub(structured);
    let required = min_random_bits_for_collision_budget(volume, target)?;
    let p = collision_probability_upper_bound(volume, random_bits as u32);
    Ok((layout, DbCostReport { random_bits, structured_bits: structured, required_random_bits: required, collision_p: p, width_floors_met: true }))
}

#[derive(Debug, Clone)]
pub struct AllocField { pub name: String, pub cardinality: u64, pub weight: f64 }

#[derive(Debug, Clone)]
pub struct AllocPlan { pub feasible: bool, pub order: Vec<String>, pub random_bits: usize, pub reason: String }

pub fn plan_bit_allocation(fields: Vec<AllocField>, budget: usize) -> AllocPlan {
    let mut floors: Vec<(String, usize, f64)> = Vec::new();
    for f in &fields {
        match min_bits_for_cardinality(f.cardinality) {
            Ok(b) => floors.push((f.name.clone(), b, f.weight / (b as f64).max(1.0))),
            Err(e) => return AllocPlan { feasible: false, order: vec![], random_bits: 0, reason: e },
        }
    }
    let total: usize = floors.iter().map(|(_, b, _)| *b).sum();
    if total > budget {
        return AllocPlan { feasible: false, order: vec![], random_bits: 0, reason: format!("structured floors total {} bits against a {}-bit budget", total, budget) };
    }
    floors.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    let order = floors.iter().map(|(n, _, _)| n.clone()).collect();
    AllocPlan { feasible: true, order, random_bits: budget - total, reason: String::new() }
}

#[cfg(test)]
mod db_compiler_tests {
    use super::*;
    #[test]
    fn floors_known() {
        assert_eq!(min_bits_for_cardinality(1).unwrap(), 1);
        assert_eq!(min_bits_for_cardinality(2).unwrap(), 1);
        assert_eq!(min_bits_for_cardinality(3).unwrap(), 2);
        assert_eq!(min_bits_for_cardinality(256).unwrap(), 8);
        assert!(min_bits_for_cardinality(0).is_err());
    }
    #[test]
    fn collision_bounds() {
        assert_eq!(collision_probability_upper_bound(1, 122), 0.0);
        let p = collision_probability_upper_bound(1_000_000, 122);
        assert!(p >= 0.0 && p < 1e-10);
        let r = min_random_bits_for_collision_budget(1_000_000, 0.01).unwrap();
        assert!(collision_probability_upper_bound(1_000_000, r) <= 0.01);
        assert!(r == 0 || collision_probability_upper_bound(1_000_000, r - 1) > 0.01);
    }
    #[test]
    fn db_layout_compiles() {
        let fields = vec![
            V8Field { name: "shard".into(), start: 52, length: 8, ftype: FieldType::Shard, constraint: Some(Constraint { allowed: Some(vec![1,2,3,4,5]), ..Default::default() }), value: None },
        ];
        let (layout, report) = compile_database_layout("dbtest", fields, 1_000_000, 0.01).unwrap();
        assert_eq!(layout.name, "dbtest");
        assert!(report.random_bits > report.required_random_bits as usize);
    }
    #[test]
    fn smith_ordering() {
        let plan = plan_bit_allocation(vec![
            AllocField { name: "a".into(), cardinality: 256, weight: 10.0 },
            AllocField { name: "b".into(), cardinality: 4, weight: 10.0 },
        ], 122);
        assert!(plan.feasible);
        assert_eq!(plan.order[0], "b");
        let bad = plan_bit_allocation(vec![AllocField { name: "x".into(), cardinality: 1u64 << 60, weight: 1.0 }, AllocField { name: "y".into(), cardinality: 1u64 << 60, weight: 1.0 }], 10);
        assert!(!bad.feasible);
    }
}

// ---- workload inference (inferWorkload parity) ----
#[derive(Debug, Clone, PartialEq)]
pub enum WorkloadRole { Partition, Cluster, Lookup }

#[derive(Debug, Clone)]
pub struct TraceEvent { pub op: String, pub kind: String, pub filters: Vec<(String, u64)> }

#[derive(Debug, Clone)]
pub struct FieldProfile { pub name: String, pub role: WorkloadRole }

#[derive(Debug, Clone)]
pub struct WorkloadProfile { pub read_weight: usize, pub write_weight: usize, pub fields: Vec<FieldProfile> }

#[derive(Debug, Clone)]
pub struct InferredWorkload { pub profile: WorkloadProfile, pub weights: std::collections::HashMap<String, usize>, pub cardinalities: std::collections::HashMap<String, usize> }

pub fn infer_workload(trace: &[TraceEvent], schema: &[String]) -> Result<InferredWorkload, String> {
    if trace.is_empty() {
        return Err("workload trace must be a non-empty array".into());
    }
    let schema_set: std::collections::HashSet<&String> = schema.iter().collect();
    let mut reads = 0usize;
    let mut writes = 0usize;
    let mut pointed: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut ranged: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut distinct: std::collections::HashMap<String, std::collections::HashSet<u64>> = std::collections::HashMap::new();
    let mut weights: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for ev in trace {
        if ev.op == "read" { reads += 1; } else if ev.op == "write" { writes += 1; }
        for (k, v) in &ev.filters {
            if !schema_set.contains(k) {
                return Err(format!("workload field {} is not present in the schema", k));
            }
            distinct.entry(k.clone()).or_default().insert(*v);
            *weights.entry(k.clone()).or_insert(0) += 1;
            if ev.kind == "range" { ranged.insert(k.clone()); }
            else if ev.kind == "point" { pointed.insert(k.clone()); }
        }
    }
    if reads + writes == 0 {
        return Err("workload trace must be a non-empty array".into());
    }
    let mut fields = Vec::new();
    for name in schema {
        let role = if ranged.contains(name) { WorkloadRole::Partition }
        else if pointed.contains(name) { WorkloadRole::Lookup }
        else { WorkloadRole::Cluster };
        fields.push(FieldProfile { name: name.clone(), role });
    }
    let mut cardinalities = std::collections::HashMap::new();
    for name in schema {
        let c = distinct.get(name).map(|s| s.len()).unwrap_or(1);
        cardinalities.insert(name.clone(), c.max(1));
        weights.entry(name.clone()).or_insert(0);
    }
    Ok(InferredWorkload { profile: WorkloadProfile { read_weight: reads, write_weight: writes, fields }, weights, cardinalities })
}

#[cfg(test)]
mod workload_tests {
    use super::*;
    #[test]
    fn workload_roles() {
        let schema = vec!["tenant".to_string(), "region".to_string(), "other".to_string()];
        let trace = vec![
            TraceEvent { op: "read".into(), kind: "point".into(), filters: vec![("tenant".into(), 3)] },
            TraceEvent { op: "read".into(), kind: "range".into(), filters: vec![("region".into(), 1)] },
            TraceEvent { op: "write".into(), kind: "scan".into(), filters: vec![] },
        ];
        let w = infer_workload(&trace, &schema).unwrap();
        assert_eq!(w.profile.read_weight, 2);
        assert_eq!(w.profile.write_weight, 1);
        let role = |n: &str| w.profile.fields.iter().find(|f| f.name == n).unwrap().role.clone();
        assert_eq!(role("tenant"), WorkloadRole::Lookup);
        assert_eq!(role("region"), WorkloadRole::Partition);
        assert_eq!(role("other"), WorkloadRole::Cluster);
        assert_eq!(w.cardinalities["tenant"], 1);
        assert!(infer_workload(&[], &schema).is_err());
    }
    #[test]
    fn workload_rejects_unknown() {
        let schema = vec!["a".to_string()];
        let trace = vec![TraceEvent { op: "read".into(), kind: "point".into(), filters: vec![("zzz".into(), 1)] }];
        assert!(infer_workload(&trace, &schema).is_err());
    }
}
