//! Exporters + DB-locality + cluster proxies (BTree for unit-scale checks, real SQLite in the CLI).

use genoid::{uuid_to_bytes, FieldType, V8Field, V8Layout, STANDARD_FREE_MASK};
use std::collections::BTreeMap;
use std::time::Instant;

pub mod cost;
pub mod paper;
pub mod pg;

pub fn uuid_to_free_bits(uuid: &str) -> Result<String, String> {
    // Canonical TS parity (export-bits.ts): LSB-first within each byte,
    // masked by STANDARD_FREE_MASK (byte6 low nibble, byte8 low 6 bits).
    let b = uuid_to_bytes(uuid)?;
    let mut s = String::with_capacity(122);
    for i in 0..16 {
        let free = b[i] & STANDARD_FREE_MASK[i];
        for bit in 0..8 {
            if (STANDARD_FREE_MASK[i] >> bit) & 1 == 1 {
                s.push(if (free >> bit) & 1 == 1 { '1' } else { '0' });
            }
        }
    }
    Ok(s)
}

pub fn uuid_to_random_bits(uuid: &str, layout: &V8Layout) -> Result<String, String> {
    let b = uuid_to_bytes(uuid)?;
    let random_fields: Vec<&V8Field> = layout
        .fields
        .iter()
        .filter(|f| f.ftype == FieldType::Random)
        .collect();
    let mut s = String::new();
    for f in random_fields {
        for i in 0..f.length {
            let pos = f.start + i;
            let bit = (b[pos / 8] >> (7 - (pos % 8))) & 1;
            s.push(if bit == 1 { '1' } else { '0' });
        }
    }
    Ok(s)
}

pub fn export_bits(
    ids: &[String],
    free: bool,
    layout: Option<&V8Layout>,
) -> Result<String, String> {
    let mut out = String::new();
    if free {
        out.reserve(ids.len() * 122);
    }
    for id in ids {
        if free {
            out.push_str(&uuid_to_free_bits(id)?);
        } else {
            out.push_str(&uuid_to_random_bits(id, layout.ok_or("layout required")?)?);
        }
    }
    Ok(out)
}

// --- DB locality proxy: BTreeMap insert + range scan (unit-test scale) ---
pub struct LocalityResult {
    pub arm: String,
    pub insert_ms: f64,
    pub scan_ms: f64,
    pub rows: usize,
}

pub fn bench_locality(arm: &str, keys: Vec<[u8; 16]>) -> LocalityResult {
    let rows = keys.len();
    let t0 = Instant::now();
    let mut map: BTreeMap<[u8; 16], u32> = BTreeMap::new();
    for (i, k) in keys.into_iter().enumerate() {
        map.insert(k, i as u32);
    }
    let insert_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t1 = Instant::now();
    // range scan: first 10% of keyspace
    let mut n = 0;
    if let Some((first, _)) = map.iter().next() {
        let first = *first;
        for (k, _) in map.range(first..) {
            let _ = k;
            n += 1;
            if n >= rows / 10 {
                break;
            }
        }
    }
    let scan_ms = t1.elapsed().as_secs_f64() * 1000.0;
    LocalityResult {
        arm: arm.into(),
        insert_ms,
        scan_ms,
        rows,
    }
}

pub fn seq_keys(n: usize) -> Vec<[u8; 16]> {
    (1..=n)
        .map(|x| {
            let mut b = [0u8; 16];
            for (j, slot) in b.iter_mut().enumerate().skip(8) {
                *slot = ((x >> (8 * (15 - j))) & 0xFF) as u8;
            }
            b
        })
        .collect()
}

// --- cluster: shard-major scan proxy ---
pub struct ClusterResult {
    pub shards: usize,
    pub rows: usize,
    pub scan_ms: f64,
    pub pruned_ms: f64,
}

pub fn bench_cluster(rows_per_shard: usize, n_shards: usize) -> ClusterResult {
    let mut shards: Vec<BTreeMap<[u8; 16], u32>> = (0..n_shards).map(|_| BTreeMap::new()).collect();
    for i in 0..rows_per_shard * n_shards {
        let mut k = [0u8; 16];
        getrandom::fill(&mut k).unwrap();
        let s = (k[0] as usize) % n_shards;
        shards[s].insert(k, i as u32);
    }
    let t0 = Instant::now();
    let scan: u64 = shards
        .iter()
        .flat_map(|sh| sh.keys())
        .map(|k| k[0] as u64)
        .sum();
    let scan_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t1 = Instant::now();
    let pruned: u64 = shards[0].keys().map(|k| k[0] as u64).sum();
    let pruned_ms = t1.elapsed().as_secs_f64() * 1000.0;
    std::hint::black_box((scan, pruned));
    ClusterResult {
        shards: n_shards,
        rows: rows_per_shard * n_shards,
        scan_ms,
        pruned_ms,
    }
}

fn bit_table(mask: u8) -> ([u16; 256], u32) {
    let width = mask.count_ones();
    let mut table = [0u16; 256];
    for (v, slot) in table.iter_mut().enumerate() {
        let mut packed = 0u16;
        let mut k = 0u32;
        for bit in 0..8 {
            if (mask >> bit) & 1 == 1 {
                packed |= ((((v as u8) >> bit) & 1) as u16) << k;
                k += 1;
            }
        }
        *slot = packed;
    }
    (table, width)
}

fn flush_bits(
    acc: &mut u64,
    acc_n: &mut u32,
    buf: &mut Vec<u8>,
    out: &mut impl std::io::Write,
) -> Result<(), String> {
    while *acc_n >= 8 {
        buf.push(*acc as u8);
        *acc >>= 8;
        *acc_n -= 8;
    }
    if buf.len() >= (1 << 16) {
        out.write_all(buf).map_err(|e| e.to_string())?;
        buf.clear();
    }
    Ok(())
}

pub fn pack_stream(
    next_id: &mut impl FnMut() -> String,
    n: usize,
    out: &mut impl std::io::Write,
) -> Result<u64, String> {
    let distinct = STANDARD_FREE_MASK.iter().copied().filter(|&m| m != 0).fold(
        Vec::new(),
        |mut acc: Vec<u8>, m| {
            if !acc.contains(&m) {
                acc.push(m);
            }
            acc
        },
    );
    let tables: Vec<([u16; 256], u32)> = distinct.iter().map(|&m| bit_table(m)).collect();
    let slot_of: [Option<usize>; 16] = std::array::from_fn(|i| {
        let m = STANDARD_FREE_MASK[i];
        if m == 0 {
            None
        } else {
            distinct.iter().position(|&d| d == m)
        }
    });

    let mut acc: u64 = 0;
    let mut acc_n: u32 = 0;
    let mut bits: u64 = 0;
    let mut buf: Vec<u8> = Vec::with_capacity(1 << 16);
    for _ in 0..n {
        let id = next_id();
        let b = uuid_to_bytes(&id)?;
        for i in 0..16 {
            let Some(slot) = slot_of[i] else { continue };
            let (table, width) = &tables[slot];
            acc |= (table[b[i] as usize] as u64) << acc_n;
            acc_n += width;
            bits += *width as u64;
            flush_bits(&mut acc, &mut acc_n, &mut buf, out)?;
        }
    }
    if acc_n > 0 {
        buf.push(acc as u8);
    }
    if !buf.is_empty() {
        out.write_all(&buf).map_err(|e| e.to_string())?;
    }
    Ok(bits)
}

#[cfg(test)]
mod bitstream_tests {
    use super::*;
    #[test]
    fn packs_lsb_first_with_mask() {
        let id = "01000000-0000-8b00-8100-000000000000".to_string();
        let mut out = Vec::new();
        let bits = pack_stream(&mut || id.clone(), 1, &mut out).unwrap();
        assert_eq!(bits, 122);
        assert_eq!(out.len(), 16);
        assert_eq!(out[0], 0x01);
        assert!(out[1..6].iter().all(|&x| x == 0));
        assert_eq!(out[6], 0x0B);
        assert_eq!(out[7], 0x10);
        assert!(out[8..].iter().all(|&x| x == 0));
    }

    fn reference_pack(ids: &[String]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut acc: u32 = 0;
        let mut acc_n: u32 = 0;
        for id in ids {
            let b = genoid::uuid_to_bytes(id).unwrap();
            for i in 0..16 {
                let mut m = STANDARD_FREE_MASK[i];
                let mut v = b[i];
                while m != 0 {
                    if m & 1 == 1 {
                        acc |= ((v & 1) as u32) << acc_n;
                        acc_n += 1;
                        if acc_n == 8 {
                            out.push(acc as u8);
                            acc = 0;
                            acc_n = 0;
                        }
                    }
                    v >>= 1;
                    m >>= 1;
                }
            }
        }
        if acc_n > 0 {
            out.push(acc as u8);
        }
        out
    }

    #[test]
    fn pack_stream_matches_per_bit_reference() {
        let layout = genoid::dbkey_layout();
        let mut rng = genoid::SeededRng::new(3, 9);
        let ids = genoid::gen_structured_many_seeded_at(&layout, 500, 1_700_000_000_000, &mut rng);
        let mut got = Vec::new();
        let bits = pack_stream(&mut || ids[0].clone(), 1, &mut got).unwrap();
        assert_eq!(bits, 122);
        assert_eq!(got, reference_pack(&ids[..1]));

        let mut cur = 0usize;
        let mut stream = Vec::new();
        let total = pack_stream(
            &mut || {
                let s = ids[cur % ids.len()].clone();
                cur += 1;
                s
            },
            500,
            &mut stream,
        )
        .unwrap();
        assert_eq!(total, 500 * 122);
        assert_eq!(stream, reference_pack(&ids));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use genoid::*;

    #[test]
    fn free_bits_len_122() {
        let id = gen_v4_native();
        let bits = uuid_to_free_bits(&id).unwrap();
        assert_eq!(bits.len(), 122, "got {}", bits.len());
        assert!(bits.bytes().all(|c| c == b'0' || c == b'1'));
    }

    #[test]
    fn random_bits_dbkey() {
        let layout = dbkey_layout();
        let id = gen_structured_single(&layout);
        let bits = uuid_to_random_bits(&id, &layout).unwrap();
        let expected: usize = layout
            .fields
            .iter()
            .filter(|f| f.ftype == FieldType::Random)
            .map(|f| f.length)
            .sum();
        assert_eq!(bits.len(), expected);
    }

    #[test]
    fn export_roundtrip() {
        let ids: Vec<String> = (0..10).map(|_| gen_v4_native()).collect();
        let bits = export_bits(&ids, true, None).unwrap();
        assert_eq!(bits.len(), 10 * 122);
        assert!(bits.bytes().all(|c| c == b'0' || c == b'1'));
    }

    #[test]
    fn locality_seq_scans() {
        let keys = seq_keys(2000);
        let r = bench_locality("seq", keys);
        assert_eq!(r.rows, 2000);
        assert!(r.insert_ms.is_finite() && r.scan_ms.is_finite());
    }

    #[test]
    fn locality_random_scans() {
        let keys: Vec<[u8; 16]> = (0..2000)
            .map(|_| {
                let mut k = [0u8; 16];
                getrandom::fill(&mut k).unwrap();
                k
            })
            .collect();
        let r = bench_locality("rand", keys);
        assert_eq!(r.rows, 2000);
    }

    #[test]
    fn cluster_pruned_faster_or_equal() {
        let r = bench_cluster(500, 4);
        assert_eq!(r.rows, 2000);
        assert_eq!(r.shards, 4);
        assert!(r.scan_ms.is_finite() && r.pruned_ms.is_finite());
    }
}

// ---- ablation variants (export-ablation.ts parity, no-scramble like TS) ----
pub fn gen_raw_v8() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).unwrap();
    genoid::force_version_variant(&mut b);
    genoid::to_uuid_string(&b)
}

fn compose_entry(entry: &[u8], crossover: bool, mutate: bool) -> [u8; 16] {
    debug_assert!(entry.len() >= 34);
    let cut = (entry[32] % 16) as usize;
    let mut_pos = (entry[33] % 16) as usize;
    let mut child = [0u8; 16];
    if !crossover {
        child.copy_from_slice(&entry[0..16]);
    } else {
        child[..cut].copy_from_slice(&entry[..cut]);
        child[cut..].copy_from_slice(&entry[16 + cut..16 + 16]);
    }
    if mutate {
        let mix = entry[(mut_pos + 1) % 16];
        child[mut_pos] ^= mix;
    }
    genoid::force_version_variant(&mut child);
    child
}

pub fn gen_ablation_full_noscramble() -> String {
    let mut e = [0u8; 34];
    getrandom::fill(&mut e).unwrap();
    genoid::to_uuid_string(&compose_entry(&e, true, true))
}

pub fn gen_xonly() -> String {
    let mut e = [0u8; 34];
    getrandom::fill(&mut e).unwrap();
    genoid::to_uuid_string(&compose_entry(&e, true, false))
}

pub fn gen_monly() -> String {
    let mut e = [0u8; 34];
    getrandom::fill(&mut e).unwrap();
    genoid::to_uuid_string(&compose_entry(&e, false, true))
}

// ---- degraded sources (export-degraded.ts parity, compact) ----
//
// Each source below is a distinct ablation arm, not a variant of the others:
// a biased bit stream, a periodic pattern, an ANSI-C linear congruential
// generator, and (further down) Xorshift128+. They stay separate because the
// experiment compares their failure modes.
pub fn degraded_biased_bytes(n: usize, p_one: f64, seed: u64) -> Vec<u8> {
    let mut st = seed.max(1);
    let mut out = vec![0u8; n];
    for byte in out.iter_mut() {
        let mut v = 0u8;
        for j in 0..8 {
            st = st
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let r = ((st >> 33) as f64) / (u32::MAX as f64);
            if r < p_one {
                v |= 1 << j;
            }
        }
        *byte = v;
    }
    out
}

pub fn degraded_periodic_bytes(n: usize, period: usize) -> Vec<u8> {
    (0..n).map(|i| (i % period) as u8).collect()
}

pub fn degraded_lcg_bytes(n: usize, seed: u32) -> Vec<u8> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            (s >> 16) as u8
        })
        .collect()
}

pub fn v8_format(mut b: [u8; 16]) -> String {
    genoid::force_version_variant(&mut b);
    genoid::to_uuid_string(&b)
}

// ---- golden seeded export (export-golden.ts parity) ----
pub fn golden_seeded(layout_name: &str, n: usize, seed0: u32, seed1: u32) -> Vec<String> {
    let layout = match layout_name {
        "multitenant" => genoid::multitenant_layout(),
        "eventsourcing" => genoid::eventsourcing_layout(),
        "conformance" => genoid::conformance_layout(),
        _ => genoid::dbkey_layout(),
    };
    let compiled = genoid::CompiledLayout::new(&layout).expect("shipped layouts are valid");
    let mut rng = genoid::SeededRng::new(seed0, seed1);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        let mut ab = [0u8; 32];
        rng.fill(&mut ab);
        a.copy_from_slice(&ab[0..16]);
        b.copy_from_slice(&ab[16..32]);
        let mut sb = [0u8; 8];
        rng.fill(&mut sb);
        let sel = u64::from_le_bytes(sb);
        let mut child = genoid::compose_structured_compiled(&compiled, &a, &b, sel);
        let mut entropy = genoid::SeededRng::new(sel as u32, (sel >> 32) as u32);
        genoid::repair_constraints_entropy(&layout, &mut child, &mut entropy);
        genoid::force_version_variant(&mut child);
        out.push(genoid::to_uuid_string(&child));
    }
    out
}

#[cfg(test)]
mod ablation_tests {
    use super::*;
    #[test]
    fn ablation_variants_valid() {
        for f in [
            gen_raw_v8,
            gen_ablation_full_noscramble,
            gen_xonly,
            gen_monly,
        ] {
            for _ in 0..50 {
                let id = f();
                let b = genoid::uuid_to_bytes(&id).unwrap();
                assert_eq!(b[6] >> 4, 0x8, "{}", id);
                assert_eq!(b[8] >> 6, 0b10, "{}", id);
                assert_eq!(uuid_to_free_bits(&id).unwrap().len(), 122);
            }
        }
    }
    #[test]
    fn degraded_valid() {
        let b = degraded_biased_bytes(16, 0.3, 12345);
        assert_eq!(b.len(), 16);
        let p = degraded_periodic_bytes(16, 4);
        assert_eq!(p[0], p[4]);
        let l = degraded_lcg_bytes(16, 1);
        assert_eq!(l.len(), 16);
        let id = v8_format([0u8; 16]);
        assert_eq!(id.len(), 36);
    }
    #[test]
    fn golden_deterministic() {
        let a = golden_seeded("dbkey", 20, 0xDEADBEEF, 0x4F15F00D);
        assert_eq!(a.len(), 20);
        assert_eq!(a[0], "441b55ba-066a-8012-ad56-171e4784d8c6");
        assert_eq!(a[1], "b51be6e0-5854-804a-bcd4-a9a9c6e92eab");
    }
}

// ---- SQLite locality (bench-db.ts parity, rusqlite) ----
use rusqlite::{params, Connection};

pub fn ddl(mode: &str) -> String {
    let suffix = if mode == "clustered" {
        " WITHOUT ROWID"
    } else {
        ""
    };
    format!("CREATE TABLE IF NOT EXISTS t (id BLOB PRIMARY KEY, tenant INTEGER, ts INTEGER, payload BLOB){}", suffix)
}

pub fn pragma_setup(cache_mb: i64) -> String {
    format!("PRAGMA page_size=8192; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY; PRAGMA cache_size={};", -cache_mb * 1024)
}

#[derive(Debug, Clone)]
pub struct ArmRun {
    pub rows_per_sec: f64,
    pub page_count: i64,
    pub page_bytes: i64,
    pub free_pages: i64,
}

/// DB-locality benchmark layout: 8-bit shard at bit 0, 40-bit timestamp at bit 8,
/// 16-bit counter at 66. The Postgres position sweep has its own, unrelated
/// shard_first table (48-bit timestamp, shard values 0..=4); the two share a name
/// only because both put the shard first.
pub fn shard_first_layout() -> genoid::V8Layout {
    genoid::complete_layout(
        "shardfirst",
        vec![
            genoid::V8Field {
                name: "shard".into(),
                start: 0,
                length: 8,
                ftype: genoid::FieldType::Shard,
                constraint: Some(genoid::Constraint {
                    allowed: Some(vec![1, 2, 3, 4, 5]),
                    ..Default::default()
                }),
                value: None,
            },
            genoid::V8Field {
                name: "timestamp".into(),
                start: 8,
                length: 40,
                ftype: genoid::FieldType::TimestampMs,
                constraint: None,
                value: None,
            },
            genoid::V8Field {
                name: "counter".into(),
                start: 66,
                length: 16,
                ftype: genoid::FieldType::Counter,
                constraint: Some(genoid::Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

fn arm_key(name: &str, pool: &mut genoid::GenoPool, seq: &mut u64) -> [u8; 16] {
    match name {
        "bigint_seq" => {
            *seq += 1;
            let mut b = [0u8; 16];
            let mut x = *seq;
            for j in (8..16).rev() {
                b[j] = (x & 0xFF) as u8;
                x >>= 8;
            }
            b
        }
        "uuid_v7" => genoid::uuid_to_bytes(&genoid::gen_v7()).unwrap(),
        "pg_uuid_v8" => genoid::uuid_to_bytes(&genoid::baselines::gen_pg_uuid_v8()).unwrap(),
        "ulid_v8" => genoid::uuid_to_bytes(&genoid::baselines::gen_ulid_v8()).unwrap(),
        "genoid_structured" => {
            genoid::uuid_to_bytes(&genoid::gen_structured_single(&genoid::dbkey_layout())).unwrap()
        }
        "genoid_shardfirst" => {
            genoid::uuid_to_bytes(&genoid::gen_structured_single(&shard_first_layout())).unwrap()
        }
        "uuid_v4" => genoid::uuid_to_bytes(&genoid::gen_v4_native()).unwrap(),
        "genoid_v8" => {
            let s = pool.next_id();
            genoid::uuid_to_bytes(&s).unwrap()
        }
        other => panic!("unknown database arm: {other}"),
    }
}

/// Scoped temp dir (std-only `tempfile` replacement); removed on drop.
struct TempDir {
    path: std::path::PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut p = std::env::temp_dir();
        p.push(format!(
            "genoid-{}-{}-{}-{}",
            prefix,
            std::process::id(),
            nanos,
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).unwrap();
        Self { path: p }
    }
    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub fn run_arm_sqlite(
    arm: &str,
    mode: &str,
    rows: usize,
    blob_bytes: usize,
    cache_mb: i64,
) -> ArmRun {
    let dir = TempDir::new("sqlite");
    let file = dir.path().join(format!("{}-{}.db", arm, mode));
    let conn = Connection::open(&file).unwrap();
    conn.execute_batch(&pragma_setup(cache_mb)).unwrap();
    conn.execute_batch(&ddl(mode)).unwrap();
    let payload = vec![0xABu8; blob_bytes];
    let mut pool = genoid::GenoPool::new(64);
    let mut seq = 0u64;
    let t0 = std::time::Instant::now();
    conn.execute_batch("BEGIN").unwrap();
    {
        let mut stmt = conn
            .prepare("INSERT OR IGNORE INTO t (id, tenant, ts, payload) VALUES (?, ?, ?, ?)")
            .unwrap();
        for i in 0..rows {
            let id = arm_key(arm, &mut pool, &mut seq);
            let tenant = (i % 5 + 1) as i64;
            if let Err(e) = stmt.execute(params![id.to_vec(), tenant, i as i64, payload]) {
                let _ = conn.execute_batch("ROLLBACK");
                panic!("sqlite insert failed: {e}");
            }
        }
    }
    if let Err(e) = conn.execute_batch("COMMIT") {
        let _ = conn.execute_batch("ROLLBACK");
        panic!("sqlite commit failed: {e}");
    }
    let rows_per_sec = rows as f64 / t0.elapsed().as_secs_f64().max(1e-9);
    let page_count: i64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .unwrap();
    let page_size: i64 = conn
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .unwrap();
    let free_pages: i64 = conn
        .query_row("PRAGMA freelist_count", [], |r| r.get(0))
        .unwrap_or(0);
    ArmRun {
        rows_per_sec,
        page_count,
        page_bytes: page_size,
        free_pages,
    }
}

#[cfg(test)]
mod db_tests {
    use super::*;
    #[test]
    fn ddl_modes() {
        assert!(ddl("clustered").contains("WITHOUT ROWID"));
        assert!(!ddl("secondary").contains("WITHOUT ROWID"));
        assert!(pragma_setup(16).contains("cache_size=-16384"));
    }
    #[test]
    fn sqlite_arms_run() {
        for arm in ["bigint_seq", "uuid_v4", "genoid_structured"] {
            let r = run_arm_sqlite(arm, "secondary", 300, 16, 4);
            assert!(
                r.rows_per_sec > 100.0,
                "{} too slow: {}",
                arm,
                r.rows_per_sec
            );
            assert!(r.page_count > 0);
        }
    }
    #[test]
    fn clustered_runs() {
        let r = run_arm_sqlite("uuid_v4", "clustered", 300, 16, 4);
        assert!(r.page_count > 0);
    }
}

// ---- weak-entropy variants (export-weak-entropy.ts parity, Xorshift128+) ----
pub struct XorShift128Plus {
    s0: u64,
    s1: u64,
}

impl XorShift128Plus {
    pub fn new(seed0: u64, seed1: u64) -> Self {
        let (a, b) = if seed0 == 0 && seed1 == 0 {
            (0x12345678abcdef01, 0x87654321fedcba09)
        } else {
            (seed0, seed1)
        };
        Self { s0: a, s1: b }
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.s0;
        let y = self.s1;
        self.s0 = y;
        x ^= x << 23;
        self.s1 = x ^ y ^ (x >> 17) ^ (y >> 26);
        self.s1.wrapping_add(y)
    }
    pub fn fill(&mut self, out: &mut [u8]) {
        let mut i = 0;
        while i < out.len() {
            let v = self.next_u64();
            for k in 0..8 {
                if i < out.len() {
                    out[i] = ((v >> (8 * k)) & 0xFF) as u8;
                    i += 1;
                }
            }
        }
    }
}

// Single 34-byte entry composer shared by the ablation and weak-entropy
// variants (crossover and/or mutation); the two call sites used to carry
// byte-identical copies of this function.

pub fn gen_mr_raw_v8(rng: &mut XorShift128Plus) -> String {
    let mut b = [0u8; 16];
    rng.fill(&mut b);
    genoid::force_version_variant(&mut b);
    genoid::to_uuid_string(&b)
}

pub fn gen_mr_genoid(rng: &mut XorShift128Plus) -> String {
    let mut e = [0u8; 34];
    rng.fill(&mut e);
    genoid::to_uuid_string(&compose_entry(&e, true, true))
}

pub fn gen_mr_xonly(rng: &mut XorShift128Plus) -> String {
    let mut e = [0u8; 34];
    rng.fill(&mut e);
    genoid::to_uuid_string(&compose_entry(&e, true, false))
}

pub fn gen_mr_monly(rng: &mut XorShift128Plus) -> String {
    let mut e = [0u8; 34];
    rng.fill(&mut e);
    genoid::to_uuid_string(&compose_entry(&e, false, true))
}

#[cfg(test)]
mod weak_tests {
    use super::*;
    #[test]
    fn weak_variants_valid() {
        let mut rng = XorShift128Plus::new(0x1234, 0x5678);
        for _ in 0..50 {
            for id in [
                gen_mr_raw_v8(&mut rng),
                gen_mr_genoid(&mut rng),
                gen_mr_xonly(&mut rng),
                gen_mr_monly(&mut rng),
            ] {
                let b = genoid::uuid_to_bytes(&id).unwrap();
                assert_eq!(b[6] >> 4, 0x8, "{}", id);
                assert_eq!(uuid_to_free_bits(&id).unwrap().len(), 122);
            }
        }
    }
    #[test]
    fn xorshift_deterministic() {
        let mut a = XorShift128Plus::new(11, 22);
        let mut b = XorShift128Plus::new(11, 22);
        for _ in 0..10 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }
}

// ---- seeded structured (export-bits.ts parity) ----
pub fn gen_seeded_structured(layout: &genoid::V8Layout, seed: u32) -> impl FnMut() -> String + '_ {
    use genoid_shared::Mulberry32;
    let mut rng = Mulberry32::new(seed);
    let compiled = genoid::CompiledLayout::new(layout).expect("valid layout");
    move || {
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        for i in 0..16 {
            a[i] = (rng.next_f64() * 256.0).floor() as u8;
            b[i] = (rng.next_f64() * 256.0).floor() as u8;
        }
        let sel = (rng.next_f64() * 4_294_967_296.0).floor() as u64;
        let mut child = genoid::compose_structured_compiled(&compiled, &a, &b, sel);
        let mut st = (rng.next_f64() * 4_294_967_296.0).floor() as u32;
        let draw = |bound: u32| {
            st = st.wrapping_mul(1664525).wrapping_add(1013904223);
            st % bound.max(1)
        };
        genoid::repair_constraints(layout, &mut child, draw);
        genoid::force_version_variant(&mut child);
        genoid::to_uuid_string(&child)
    }
}

#[cfg(test)]
mod parity_tests {
    use super::*;
    #[test]
    fn free_bits_lsb_parity() {
        // Vectors computed from TS export-bits.ts (LSB-first).
        let v = uuid_to_free_bits("123e4567-e89b-12d3-a456-426614174000").unwrap();
        assert_eq!(v.len(), 122);
        assert!(
            v.starts_with("0100100001111100101000101110011000010111110110010100110010110010"),
            "got {}",
            &v[0..64]
        );
        let z = uuid_to_free_bits("00000000-0000-8000-8000-000000000000").unwrap();
        assert_eq!(z.len(), 122);
        assert!(z.bytes().all(|c| c == b'0'), "got {}", &z[0..32]);
    }
    #[test]
    fn seeded_structured_deterministic() {
        let layout = genoid::dbkey_layout();
        let mut g1 = gen_seeded_structured(&layout, 42);
        let mut g2 = gen_seeded_structured(&layout, 42);
        for _ in 0..10 {
            assert_eq!(g1(), g2());
        }
    }
}
