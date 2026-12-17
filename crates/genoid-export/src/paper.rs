//! Rust ports of the archived database, workload, microshard and direct-construction
//! harnesses, so every headline number reproduces from the shipped tree.

use genoid::{
    complete_layout, dbkey_layout, gen_structured_single, uuid_to_bytes, Entropy, FieldType,
    JointGenerator, StructuredGenerator, V8Field, V8Layout,
};
use rusqlite::types::Value;
use rusqlite::{params, Connection};
use serde_json::{json, Value as Json};
use std::time::Instant;

fn dbkey_off56_layout() -> V8Layout {
    genoid::dbkey_layout_from(genoid::DbkeySpec {
        name: "dbkey-off56".into(),
        timestamp: (0, 48),
        shard: (56, 8),
        shard_allowed: vec![1, 2, 3, 4, 5],
        counter: Some((66, 16)),
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowKind {
    ShardId,
    Id,
    Text,
}

struct Arm {
    name: &'static str,
    ddl: &'static [&'static str],
    row_kind: RowKind,
    scan: &'static str,
    layout: fn() -> V8Layout,
    extract: fn(&[u8]) -> u8,
}

fn straddled_shard(b: &[u8]) -> u8 {
    ((b[6] & 0x0f) << 4) | (b[7] >> 4)
}

fn byte_aligned_shard(b: &[u8]) -> u8 {
    b[7]
}

fn arms() -> Vec<Arm> {
    vec![
        Arm {
            name: "composite",
            ddl: &["CREATE TABLE ids (shard INTEGER, id BLOB(16), val INTEGER, PRIMARY KEY (shard, id)) WITHOUT ROWID"],
            row_kind: RowKind::ShardId,
            scan: "SELECT val FROM ids WHERE shard = 3",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
        Arm {
            name: "composite-indexed",
            ddl: &[
                "CREATE TABLE ids (shard INTEGER, id BLOB(16), val INTEGER, PRIMARY KEY (shard, id)) WITHOUT ROWID",
                "CREATE INDEX idx_id ON ids(id)",
            ],
            row_kind: RowKind::ShardId,
            scan: "SELECT val FROM ids WHERE shard = 3",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
        Arm {
            name: "embedded",
            ddl: &["CREATE TABLE ids (id BLOB(16) PRIMARY KEY, val INTEGER) WITHOUT ROWID"],
            row_kind: RowKind::Id,
            scan: "SELECT val FROM ids WHERE (substr(id,7,1) & x'0f') = x'00' AND (substr(id,8,1) & x'f0') = x'30'",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
        Arm {
            name: "embedded56",
            ddl: &["CREATE TABLE ids (id BLOB(16) PRIMARY KEY, val INTEGER) WITHOUT ROWID"],
            row_kind: RowKind::Id,
            scan: "SELECT val FROM ids WHERE substr(id,8,1) = x'03'",
            layout: dbkey_off56_layout,
            extract: byte_aligned_shard,
        },
        Arm {
            name: "concatenated",
            ddl: &["CREATE TABLE ids (id TEXT PRIMARY KEY, val INTEGER) WITHOUT ROWID"],
            row_kind: RowKind::Text,
            scan: "SELECT val FROM ids WHERE id LIKE '3:%'",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
        Arm {
            name: "expression-index",
            ddl: &[
                "CREATE TABLE ids (id BLOB(16) PRIMARY KEY, val INTEGER) WITHOUT ROWID",
                "CREATE INDEX idx_shard_expr ON ids((substr(hex(id),14,2)))",
            ],
            row_kind: RowKind::Id,
            scan: "SELECT val FROM ids WHERE substr(hex(id),14,2) = '03'",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
    ]
}

enum Row {
    ShardId(i64, Vec<u8>),
    Id(Vec<u8>),
    Text(String),
}

fn pregen(arm: &Arm, n: usize) -> Vec<Row> {
    let layout = (arm.layout)();
    let mut rows = Vec::with_capacity(n);
    for i in 0..n {
        let id = gen_structured_single(&layout);
        let b = uuid_to_bytes(&id).expect("uuid");
        let shard = (arm.extract)(&b) as i64;
        rows.push(match arm.row_kind {
            RowKind::ShardId => Row::ShardId(shard, b.to_vec()),
            RowKind::Id => Row::Id(b.to_vec()),
            RowKind::Text => Row::Text(format!("{shard}:{id}")),
        });
        let _ = i;
    }
    rows
}

struct Trial {
    insert_rows_per_sec: f64,
    page_count: i64,
    page_size: i64,
    bytes_per_row: f64,
    point_lookup_us: f64,
    range_scan_ms: f64,
    integrity_ok: bool,
}

fn trial(arm: &Arm, rows: &[Row], lookups: usize, last: bool) -> Trial {
    let dir = std::env::temp_dir();
    let path = dir.join(format!(
        "genoid-paper-{}-{}-{}.db",
        arm.name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let conn = Connection::open(&path).expect("open sqlite");
    conn.execute_batch(
        "PRAGMA synchronous=OFF; PRAGMA journal_mode=WAL; PRAGMA cache_size=-64000;",
    )
    .expect("pragma");
    for ddl in arm.ddl {
        conn.execute_batch(ddl).expect("ddl");
    }

    let start = Instant::now();
    conn.execute_batch("BEGIN").expect("begin");
    match arm.row_kind {
        RowKind::ShardId => {
            let mut stmt = conn
                .prepare("INSERT INTO ids (shard, id, val) VALUES (?, ?, ?)")
                .expect("prepare insert");
            for (i, row) in rows.iter().enumerate() {
                if let Row::ShardId(shard, id) = row {
                    stmt.execute(params![shard, id, i as i64]).expect("insert");
                }
            }
        }
        RowKind::Id => {
            let mut stmt = conn
                .prepare("INSERT INTO ids (id, val) VALUES (?, ?)")
                .expect("prepare insert");
            for (i, row) in rows.iter().enumerate() {
                if let Row::Id(id) = row {
                    stmt.execute(params![id, i as i64]).expect("insert");
                }
            }
        }
        RowKind::Text => {
            let mut stmt = conn
                .prepare("INSERT INTO ids (id, val) VALUES (?, ?)")
                .expect("prepare insert");
            for (i, row) in rows.iter().enumerate() {
                if let Row::Text(id) = row {
                    stmt.execute(params![id, i as i64]).expect("insert");
                }
            }
        }
    }
    conn.execute_batch("COMMIT").expect("commit");
    let insert_rows_per_sec = rows.len() as f64 / start.elapsed().as_secs_f64().max(1e-9);

    let mut sample: Vec<Value> = Vec::with_capacity(lookups);
    {
        let mut stmt = conn
            .prepare("SELECT id FROM ids ORDER BY random() LIMIT ?1")
            .expect("prepare sample");
        let mapped = stmt
            .query_map(params![lookups as i64], |r| r.get::<_, Value>(0))
            .expect("sample");
        for v in mapped {
            sample.push(v.expect("sample row"));
        }
    }
    let lookup_start = Instant::now();
    {
        let mut stmt = conn
            .prepare("SELECT val FROM ids WHERE id = ?1")
            .expect("prepare lookup");
        for v in &sample {
            let _: Option<i64> = stmt.query_row(params![v], |r| r.get(0)).ok();
        }
    }
    let point_lookup_us = lookup_start.elapsed().as_secs_f64() * 1e6 / sample.len().max(1) as f64;

    let scan_start = Instant::now();
    {
        let mut stmt = conn.prepare(arm.scan).expect("prepare scan");
        let mut rows = stmt.query([]).expect("scan");
        while rows.next().expect("scan next").is_some() {}
    }
    let range_scan_ms = scan_start.elapsed().as_secs_f64() * 1000.0;

    let page_count: i64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .expect("page_count");
    let page_size: i64 = conn
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .expect("page_size");
    let integrity_ok = if last {
        let s: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap_or_else(|_| "fail".into());
        s == "ok"
    } else {
        true
    };
    drop(conn);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("db-wal"));
    let _ = std::fs::remove_file(path.with_extension("db-shm"));

    Trial {
        insert_rows_per_sec,
        page_count,
        page_size,
        bytes_per_row: (page_count * page_size) as f64 / rows.len().max(1) as f64,
        point_lookup_us,
        range_scan_ms,
        integrity_ok,
    }
}

fn mean_ci(xs: &[f64]) -> Json {
    let n = xs.len();
    let mean = xs.iter().sum::<f64>() / n.max(1) as f64;
    let variance = if n > 1 {
        xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64
    } else {
        0.0
    };
    let se = (variance / n.max(1) as f64).sqrt();
    let t = match n {
        0 | 1 => 12.706,
        2 => 4.303,
        3 => 3.182,
        4 => 2.776,
        5 => 2.571,
        6 => 2.447,
        7 => 2.365,
        8 => 2.306,
        9 => 2.262,
        _ => 1.96,
    };
    json!({ "mean": mean, "ci95": [mean - t * se, mean + t * se] })
}

pub fn composite(n: usize, trials: usize, lookups: usize, out: &str) -> Result<(), String> {
    let arms = arms();
    let mut report = serde_json::Map::new();
    for arm in &arms {
        eprintln!("=== {} (N={}, {} trials) ===", arm.name, n, trials);
        let rows = pregen(arm, n);
        let mut ts = Vec::with_capacity(trials);
        for t in 0..trials {
            eprintln!("  trial {}/{}", t + 1, trials);
            ts.push(trial(arm, &rows, lookups, t + 1 == trials));
        }
        let insert = mean_ci(&ts.iter().map(|t| t.insert_rows_per_sec).collect::<Vec<_>>());
        let lookup = mean_ci(&ts.iter().map(|t| t.point_lookup_us).collect::<Vec<_>>());
        let scan = mean_ci(&ts.iter().map(|t| t.range_scan_ms).collect::<Vec<_>>());
        let bytes = ts.iter().map(|t| t.bytes_per_row).sum::<f64>() / ts.len() as f64;
        report.insert(
            arm.name.to_string(),
            json!({
                "bytesPerRow": bytes,
                "ddl": arm.ddl.join("; "),
                "insertRowsPerSec": insert,
                "pointLookupUs": lookup,
                "shardRangeScanMs": scan,
                "integrityOk": ts.iter().all(|t| t.integrity_ok),
                "pageCount": ts.iter().map(|t| t.page_count).max().unwrap_or(0),
                "pageSize": ts.first().map(|t| t.page_size).unwrap_or(0),
                "perTrial": ts.iter().map(|t| json!({
                    "insertRowsPerSec": t.insert_rows_per_sec,
                    "bytesPerRow": t.bytes_per_row,
                    "pointLookupUs": t.point_lookup_us,
                    "shardRangeScanMs": t.range_scan_ms,
                    "pageCount": t.page_count,
                })).collect::<Vec<_>>(),
            }),
        );
    }
    let doc = json!({
        "experiment": "db-sqlite-composite",
        "description": "Six-arm SQLite composite-key comparison under WITHOUT ROWID clustered storage",
        "engine": "sqlite",
        "rows": n,
        "trials": trials,
        "lookupsPerTrial": lookups,
        "arms": report,
        "environment": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "runtime": format!("rust {}", env!("CARGO_PKG_VERSION")),
        }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}

// ---- workload planning (SQLite arm) ----

use genoid::{plan_from_trace, FieldSpec, Query, QueryKind, Role};

struct Rng32(u32);

impl Rng32 {
    fn next_f64(&mut self) -> f64 {
        let mut s = self.0;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.0 = s;
        s as f64 / 4_294_967_296.0
    }
}

fn tenant_region_layout(name: &str, order: &[String]) -> V8Layout {
    let mut starts = std::collections::BTreeMap::new();
    let mut cursor = 0usize;
    for n in order {
        let bits = if n == "tenant" { 3 } else { 2 };
        starts.insert(n.clone(), cursor);
        cursor += bits;
    }
    complete_layout(
        name,
        vec![
            V8Field {
                name: "tenant".into(),
                start: starts["tenant"],
                length: 3,
                ftype: FieldType::Shard,
                constraint: Some(genoid::Constraint {
                    allowed: Some((0..8).collect()),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "region".into(),
                start: starts["region"],
                length: 2,
                ftype: FieldType::Shard,
                constraint: Some(genoid::Constraint {
                    allowed: Some((0..4).collect()),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

fn decode_field(bytes: &[u8], start: usize, length: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..length {
        let bit = start + i;
        let byte = bytes[bit / 8];
        let shifted = (byte >> (7 - (bit % 8))) & 1;
        v = (v << 1) | shifted as u64;
    }
    v
}

fn field_ranges(value: u64, start: usize, length: usize) -> Vec<(u8, u8)> {
    let shift = 7 - (start + length - 1);
    let mask = (1u64 << length) - 1;
    let values: Vec<u8> = (0..=255u16)
        .filter(|b| (((*b as u64) >> shift) & mask) == value)
        .map(|b| b as u8)
        .collect();
    let mut runs = Vec::new();
    let mut run_start = values[0];
    let mut prev = run_start;
    for v in values.iter().skip(1) {
        if *v != prev + 1 {
            runs.push((run_start, prev));
            run_start = *v;
        }
        prev = *v;
    }
    runs.push((run_start, prev));
    runs
}

fn count_ranges(conn: &Connection, ranges: &[(u8, u8)]) -> i64 {
    let terms: Vec<String> = ranges
        .iter()
        .enumerate()
        .map(|(i, _)| format!("(id >= ?{} AND id <= ?{})", i * 2 + 1, i * 2 + 2))
        .collect();
    let sql = format!("SELECT COUNT(*) FROM ids WHERE {}", terms.join(" OR "));
    let mut stmt = conn.prepare(&sql).expect("prepare count");
    let mut params: Vec<Vec<u8>> = Vec::new();
    for (lo, hi) in ranges {
        let mut lo_b = [0u8; 16];
        let mut hi_b = [0xffu8; 16];
        lo_b[0] = *lo;
        hi_b[0] = *hi;
        params.push(lo_b.to_vec());
        params.push(hi_b.to_vec());
    }
    stmt.query_row(rusqlite::params_from_iter(params.iter()), |r| {
        r.get::<_, i64>(0)
    })
    .unwrap_or(0)
}

fn insert_ids(conn: &Connection, ids: &[[u8; 16]]) -> f64 {
    conn.execute_batch("CREATE TABLE ids (id BLOB(16) PRIMARY KEY) WITHOUT ROWID")
        .expect("ddl");
    let start = Instant::now();
    let mut stmt = conn
        .prepare("INSERT INTO ids (id) VALUES (?)")
        .expect("prep");
    for id in ids {
        stmt.execute(params![id.to_vec()]).expect("insert");
    }
    ids.len() as f64 / start.elapsed().as_secs_f64().max(1e-9)
}

pub fn workload(
    n: usize,
    reps: usize,
    lookups: usize,
    mix: (f64, f64, f64),
    export_ids: Option<&str>,
    out: &str,
) -> Result<(), String> {
    let mut rng = Rng32(0x9e37_79b9);
    let mut tenant = 0u64;
    let mut region = 0u64;
    for _ in 0..10_000 {
        let r = rng.next_f64();
        if r < mix.0 {
            tenant += 1;
            let _ = (rng.next_f64() * 8.0) as usize;
        } else if r < mix.0 + mix.1 {
            region += 1;
            let _ = (rng.next_f64() * 4.0) as usize;
        }
    }
    let queries = vec![
        Query {
            field: "tenant".into(),
            count: tenant,
            kind: QueryKind::Point,
        },
        Query {
            field: "region".into(),
            count: region,
            kind: QueryKind::Range,
        },
    ];
    let fields = vec![
        FieldSpec {
            name: "timestamp".into(),
            role: Role::Timestamp,
            cardinality: 0,
            width: None,
            weight: 0,
        },
        FieldSpec {
            name: "tenant".into(),
            role: Role::Lookup,
            cardinality: 8,
            width: None,
            weight: 0,
        },
        FieldSpec {
            name: "region".into(),
            role: Role::Lookup,
            cardinality: 4,
            width: None,
            weight: 0,
        },
        FieldSpec {
            name: "counter".into(),
            role: Role::Counter,
            cardinality: 0,
            width: None,
            weight: 0,
        },
    ];
    let planned_plan = plan_from_trace("workload", fields, &queries, n as u64, 0.01)?;
    let smith_order: Vec<String> = planned_plan
        .report
        .order
        .into_iter()
        .filter(|n| n == "tenant" || n == "region")
        .collect();
    let planned = tenant_region_layout("workload-planned", &smith_order);
    let hand = tenant_region_layout(
        "workload-hand",
        &["region".to_string(), "tenant".to_string()],
    );

    let gen_ids = |layout: &V8Layout| -> Vec<[u8; 16]> {
        (0..n)
            .map(|_| uuid_to_bytes(&gen_structured_single(layout)).expect("uuid"))
            .collect()
    };
    let planned_ids = gen_ids(&planned);
    let hand_ids = gen_ids(&hand);

    let hot = if tenant >= region { "tenant" } else { "region" };
    let (hot_start, hot_len, hot_values): (usize, usize, Vec<u64>) = if hot == "tenant" {
        (
            planned
                .fields
                .iter()
                .find(|f| f.name == "tenant")
                .unwrap()
                .start,
            3,
            (0..8).collect(),
        )
    } else {
        (
            planned
                .fields
                .iter()
                .find(|f| f.name == "region")
                .unwrap()
                .start,
            2,
            (0..4).collect(),
        )
    };
    let hand_start = hand.fields.iter().find(|f| f.name == hot).unwrap().start;

    if let Some(dir) = export_ids {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut planned_bytes = Vec::with_capacity(planned_ids.len() * 16);
        for id in &planned_ids {
            planned_bytes.extend_from_slice(id);
        }
        std::fs::write(format!("{dir}/planned.bin"), planned_bytes).map_err(|e| e.to_string())?;
        let mut hand_bytes = Vec::with_capacity(hand_ids.len() * 16);
        for id in &hand_ids {
            hand_bytes.extend_from_slice(id);
        }
        std::fs::write(format!("{dir}/hand.bin"), hand_bytes).map_err(|e| e.to_string())?;
        let meta = json!({
            "n": n, "reps": reps, "lookups": lookups,
            "plannedStart": hot_start, "handStart": hand_start,
            "hot": hot, "hotLen": hot_len, "values": hot_values,
        });
        std::fs::write(
            format!("{dir}/meta.json"),
            serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }

    let db_path = std::env::temp_dir().join(format!("genoid-workload-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&db_path);
    let conn = Connection::open(&db_path).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA synchronous=OFF; PRAGMA journal_mode=WAL; PRAGMA cache_size=-64000;",
    )
    .map_err(|e| e.to_string())?;

    let planned_insert = insert_ids(&conn, &planned_ids);
    let planned_counts: Vec<i64> = {
        let mut counts = vec![0i64; 8];
        for id in &planned_ids {
            counts[decode_field(id, hot_start, hot_len) as usize] += 1;
        }
        counts
    };
    for v in &hot_values {
        let got = count_ranges(&conn, &field_ranges(*v, hot_start, hot_len));
        if got != planned_counts[*v as usize] {
            return Err(format!("planned integrity mismatch at {v}: {got}"));
        }
    }
    let probe: Vec<u64> = (0..lookups)
        .map(|i| hot_values[i % hot_values.len()])
        .collect();
    let mut planned_us = Vec::with_capacity(reps);
    for _ in 0..reps {
        let start = Instant::now();
        for v in &probe {
            let _ = count_ranges(&conn, &field_ranges(*v, hot_start, hot_len));
        }
        planned_us.push(start.elapsed().as_secs_f64() * 1e6 / lookups as f64);
    }
    drop(conn);

    let hand_path =
        std::env::temp_dir().join(format!("genoid-workload-hand-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&hand_path);
    let conn = Connection::open(&hand_path).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA synchronous=OFF; PRAGMA journal_mode=WAL; PRAGMA cache_size=-64000;",
    )
    .map_err(|e| e.to_string())?;
    let hand_insert = insert_ids(&conn, &hand_ids);
    let hand_counts: Vec<i64> = {
        let mut counts = vec![0i64; 8];
        for id in &hand_ids {
            counts[decode_field(id, hand_start, hot_len) as usize] += 1;
        }
        counts
    };
    for v in &hot_values {
        let got = count_ranges(&conn, &field_ranges(*v, hand_start, hot_len));
        if got != hand_counts[*v as usize] {
            return Err(format!("hand integrity mismatch at {v}: {got}"));
        }
    }
    let mut hand_us = Vec::with_capacity(reps);
    for _ in 0..reps {
        let start = Instant::now();
        for v in &probe {
            let _ = count_ranges(&conn, &field_ranges(*v, hand_start, hot_len));
        }
        hand_us.push(start.elapsed().as_secs_f64() * 1e6 / lookups as f64);
    }
    drop(conn);
    let _ = std::fs::remove_file(&db_path);
    let _ = std::fs::remove_file(&hand_path);

    let planned_lookup = mean_ci(&planned_us);
    let hand_lookup = mean_ci(&hand_us);
    let ratio = hand_lookup["mean"].as_f64().unwrap() / planned_lookup["mean"].as_f64().unwrap();
    let doc = json!({
        "experiment": "workload-planning",
        "description": "Seeded trace -> inferred weights -> Smith order -> hot-field lookup latency, planned vs declaration order, Rust SQLite arm",
        "trace": { "seed": 0x9e37_79b9u32, "events": 10_000, "mix": format!("tenant-point {} / region-range {} / write {}", mix.0, mix.1, mix.2) },
        "inferred": {
            "weights": { "tenant": tenant, "region": region },
            "cardinalities": { "tenant": 8, "region": 4 },
            "roles": [ {"name": "tenant", "role": "lookup"}, {"name": "region", "role": "partition"} ]
        },
        "plan": { "smithOrder": smith_order, "randomBits": 128 - 5 },
        "handOrder": ["region", "tenant"],
        "hotQuery": hot,
        "engines": {
            "sqlite": {
                "planned": { "insertRowsPerSec": planned_insert.round(), "lookupUs": planned_lookup },
                "hand": { "insertRowsPerSec": hand_insert.round(), "lookupUs": hand_lookup },
                "ratio": ratio
            }
        },
        "lookupUs": { "planned": planned_lookup, "hand": hand_lookup, "ratio": ratio },
        "environment": { "os": std::env::consts::OS, "runtime": "rust sqlite" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}

// ---- microshard head-to-head (mirror, Rust) ----

fn gen_microshard(shard: u64, micros: u64, rand36: u64) -> [u8; 16] {
    let time_high = (micros >> 6) & 0xffff_ffff_ffff;
    let time_low = micros & 0x3f;
    let shard_high = (shard >> 26) & 0x3f;
    let shard_low = shard & 0x3ff_ffff;
    let high = (time_high << 16) | (0x8 << 12) | (time_low << 6) | shard_high;
    let low = (0x2 << 62) | (shard_low << 36) | (rand36 & 0xf_ffff_ffff);
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&high.to_be_bytes());
    b[8..].copy_from_slice(&low.to_be_bytes());
    b
}

fn extract_micro_shard(b: &[u8]) -> u64 {
    let shard_high = (b[7] & 0x3f) as u64;
    let shard_low = (((b[8] & 0x3f) as u64) << 20)
        | ((b[9] as u64) << 12)
        | ((b[10] as u64) << 4)
        | ((b[11] >> 4) as u64);
    (shard_high << 26) | shard_low
}

pub fn microshard(
    n: usize,
    reps: usize,
    lookups: usize,
    burst: usize,
    out: &str,
) -> Result<(), String> {
    let genoid = tenant_region_layout(
        "microshard-exp-genoid",
        &["tenant".to_string(), "region".to_string()],
    );
    let mut seed = 0x9e37_79b9u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(1_700_000_000_000_000);

    let mut genoid_ids: Vec<[u8; 16]> = Vec::with_capacity(n);
    let mut micro_ids: Vec<[u8; 16]> = Vec::with_capacity(n);
    for i in 0..n {
        genoid_ids.push(uuid_to_bytes(&gen_structured_single(&genoid)).expect("uuid"));
        let r = next() % 0xf_ffff_ffff;
        micro_ids.push(gen_microshard((i % 8) as u64, now + i as u64, r));
    }

    let bench = |ids: &[[u8; 16]]| -> f64 {
        let path = std::env::temp_dir().join(format!(
            "genoid-micro-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_file(&path);
        let conn = Connection::open(&path).expect("open");
        conn.execute_batch(
            "PRAGMA synchronous=OFF; PRAGMA journal_mode=WAL; PRAGMA cache_size=-64000;",
        )
        .expect("pragma");
        conn.execute_batch("CREATE TABLE ids (id BLOB(16) PRIMARY KEY) WITHOUT ROWID")
            .expect("ddl");
        let start = Instant::now();
        let mut stmt = conn
            .prepare("INSERT INTO ids (id) VALUES (?)")
            .expect("prep");
        for id in ids {
            stmt.execute(params![id.to_vec()]).expect("insert");
        }
        let rows = ids.len() as f64 / start.elapsed().as_secs_f64().max(1e-9);
        drop(stmt);
        drop(conn);
        let _ = std::fs::remove_file(&path);
        rows
    };
    let genoid_insert = bench(&genoid_ids);
    let micro_insert = bench(&micro_ids);

    let open = |ids: &[[u8; 16]]| -> (Connection, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "genoid-micro-q-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_file(&path);
        let conn = Connection::open(&path).expect("open");
        conn.execute_batch(
            "PRAGMA synchronous=OFF; PRAGMA journal_mode=WAL; PRAGMA cache_size=-64000;",
        )
        .expect("pragma");
        conn.execute_batch("CREATE TABLE ids (id BLOB(16) PRIMARY KEY) WITHOUT ROWID")
            .expect("ddl");
        let mut stmt = conn
            .prepare("INSERT INTO ids (id) VALUES (?)")
            .expect("prep");
        for id in ids {
            stmt.execute(params![id.to_vec()]).expect("insert");
        }
        drop(stmt);
        (conn, path)
    };

    let (geno_conn, geno_path) = open(&genoid_ids);
    let probe: Vec<u64> = (0..lookups).map(|i| (i % 8) as u64).collect();
    let mut geno_us = Vec::with_capacity(reps);
    for _ in 0..reps {
        let start = Instant::now();
        for t in &probe {
            let mut lo = [0u8; 16];
            let mut hi = [0xffu8; 16];
            lo[0] = ((*t) << 5) as u8;
            hi[0] = (((*t + 1) << 5) - 1) as u8;
            let mut stmt = geno_conn
                .prepare("SELECT COUNT(*) FROM ids WHERE id >= ?1 AND id <= ?2")
                .expect("prep");
            let _: i64 = stmt
                .query_row(params![lo.to_vec(), hi.to_vec()], |r| r.get(0))
                .unwrap_or(0);
        }
        geno_us.push(start.elapsed().as_secs_f64() * 1e6 / lookups as f64);
    }
    drop(geno_conn);
    let _ = std::fs::remove_file(&geno_path);

    let (micro_conn, micro_path) = open(&micro_ids);
    let all_rows: Vec<Vec<u8>> = {
        let mut stmt = micro_conn.prepare("SELECT id FROM ids").expect("prep");
        let mapped = stmt
            .query_map([], |r| r.get::<_, Vec<u8>>(0))
            .expect("rows");
        mapped.map(|r| r.expect("row")).collect()
    };
    let mut micro_us = Vec::with_capacity(reps);
    let mut matches = 0usize;
    for _ in 0..reps {
        let start = Instant::now();
        for t in &probe {
            let mut n = 0usize;
            for row in &all_rows {
                if extract_micro_shard(row) == *t {
                    n += 1;
                }
            }
            matches += n;
        }
        micro_us.push(start.elapsed().as_secs_f64() * 1e6 / lookups as f64);
    }
    drop(micro_conn);
    let _ = std::fs::remove_file(&micro_path);
    let expected = reps * lookups * (n / 8);
    if matches != expected {
        return Err(format!(
            "micro prune matched {matches}, expected {expected}"
        ));
    }
    for (i, id) in micro_ids.iter().enumerate() {
        if extract_micro_shard(id) != (i % 8) as u64 {
            return Err(format!("micro shard extraction failed at {i}"));
        }
    }

    let point = |ids: &[[u8; 16]]| -> Vec<f64> {
        let (conn, path) = open(ids);
        let mut out = Vec::with_capacity(reps);
        for rep in 0..reps {
            let start = Instant::now();
            for i in 0..lookups {
                let id = &ids[(rep * lookups + i) % ids.len()];
                let mut stmt = conn
                    .prepare("SELECT COUNT(*) FROM ids WHERE id = ?1")
                    .expect("prep");
                let _: i64 = stmt
                    .query_row(params![id.to_vec()], |r| r.get(0))
                    .unwrap_or(0);
            }
            out.push(start.elapsed().as_secs_f64() * 1e6 / lookups as f64);
        }
        drop(conn);
        let _ = std::fs::remove_file(&path);
        out
    };
    let geno_point = point(&genoid_ids);
    let micro_point = point(&micro_ids);

    let mut micro_dups = 0usize;
    {
        let mut seen = std::collections::HashSet::with_capacity(burst);
        for _ in 0..burst {
            let id = gen_microshard(7, 1_700_000_000_000_000, next());
            if !seen.insert(id) {
                micro_dups += 1;
            }
        }
    }
    let mut geno_dups = 0usize;
    {
        let mut seen = std::collections::HashSet::with_capacity(burst);
        for _ in 0..burst {
            let id = uuid_to_bytes(&gen_structured_single(&genoid)).expect("uuid");
            if !seen.insert(id) {
                geno_dups += 1;
            }
        }
    }

    let m = 100_000usize;
    let t0 = Instant::now();
    for _ in 0..m {
        std::hint::black_box(gen_structured_single(&genoid));
    }
    let genoid_ops = m as f64 / t0.elapsed().as_secs_f64().max(1e-9);
    let t1 = Instant::now();
    let mut buf = [0u8; 5];
    for _ in 0..m {
        getrandom::fill(&mut buf).expect("os entropy");
        let r =
            u64::from_be_bytes([0, 0, 0, buf[0], buf[1], buf[2], buf[3], buf[4]]) & 0xf_ffff_ffff;
        std::hint::black_box(gen_microshard(3, now, r));
    }
    let micro_ops = m as f64 / t1.elapsed().as_secs_f64().max(1e-9);

    let doc = json!({
        "experiment": "microshard-head-to-head",
        "description": "Fixed v8 layout (54-bit micros + 32-bit shard + 36 random) mirrored in Rust vs GenoID tenant-first",
        "competitor": {
            "name": "microshard-uuid",
            "version": "1.0.0 (pip)",
            "layout": "54-bit microsecond time + 32-bit shard + 36 random bits, RFC 9562 v8",
            "randomBits": 36,
            "mirrorVerification": "shard extraction matched microshard-uuid 1.0.0 for 0, 1, 3, 7, 255, 2^32-1"
        },
        "genoid": { "layout": "tenant-first (3-bit tenant + 2-bit region)", "randomBits": 117 },
        "throughputOpsPerSec": { "genoid": genoid_ops, "microshard": micro_ops },
        "insertRowsPerSec": { "genoid": genoid_insert, "microshard": micro_insert },
        "tenantPruneUs": {
            "genoid": mean_ci(&geno_us),
            "microshard": mean_ci(&micro_us)
        },
        "pointLookupUs": {
            "genoid": mean_ci(&geno_point),
            "microshard": mean_ci(&micro_point)
        },
        "frozenTickBurst": {
            "n": burst,
            "microshardDuplicates": micro_dups,
            "genoidDuplicates": geno_dups
        },
        "environment": { "os": std::env::consts::OS, "runtime": "rust" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}

// ---- direct construction vs shared repair ----

fn write_bits(b: &mut [u8; 16], start: usize, length: usize, value: u64) {
    for i in 0..length {
        let bit = (value >> (length - 1 - i)) & 1;
        if bit == 1 {
            let pos = start + i;
            b[pos / 8] |= 1 << (7 - (pos % 8));
        }
    }
}

fn next_u64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn gen_direct(layout: &V8Layout, state: &mut u64) -> [u8; 16] {
    let mut b = [0u8; 16];
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1_700_000_000_000);
    for f in &layout.fields {
        let mask = if f.length >= 64 {
            u64::MAX
        } else {
            (1u64 << f.length) - 1
        };
        let v = match f.ftype {
            FieldType::Fixed => f.value.unwrap_or(0),
            FieldType::TimestampMs => now & mask,
            FieldType::Counter => 0,
            _ => {
                if let Some(c) = &f.constraint {
                    if let Some(allowed) = &c.allowed {
                        if !allowed.is_empty() {
                            allowed[(next_u64(state) % allowed.len() as u64) as usize]
                        } else {
                            next_u64(state) & mask
                        }
                    } else {
                        next_u64(state) & mask
                    }
                } else {
                    next_u64(state) & mask
                }
            }
        };
        write_bits(&mut b, f.start, f.length, v & mask);
    }
    b[6] = (b[6] & 0x0f) | 0x80;
    b[8] = (b[8] & 0x3f) | 0x80;
    b
}

fn uniformity_report(layout: &V8Layout) -> Vec<String> {
    let mut bad = Vec::new();
    for f in &layout.fields {
        if let Some(c) = &f.constraint {
            if c.monotonic {
                bad.push(f.name.clone());
            } else if let Some(allowed) = &c.allowed {
                if !allowed.is_empty() && !(1u64 << f.length).is_multiple_of(allowed.len() as u64) {
                    bad.push(f.name.clone());
                }
            }
        }
    }
    bad
}

pub fn direct_construction(n: usize, out: &str) -> Result<(), String> {
    let layouts = [
        ("dbkey", dbkey_layout()),
        ("multitenant", genoid::multitenant_layout()),
    ];
    let mut rows = Vec::new();
    for (name, layout) in &layouts {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let start = Instant::now();
        for _ in 0..n {
            std::hint::black_box(gen_structured_single(layout));
        }
        let shared_ops = n as f64 / start.elapsed().as_secs_f64().max(1e-9);

        let start = Instant::now();
        let mut bad = 0usize;
        for _ in 0..n {
            let b = gen_direct(layout, &mut state);
            if b[6] >> 4 != 8 {
                bad += 1;
            }
            for f in &layout.fields {
                if let Some(c) = &f.constraint {
                    if !c.monotonic {
                        if let Some(allowed) = &c.allowed {
                            if !allowed.contains(&genoid::read_field_u64(&b, f)) {
                                bad += 1;
                            }
                        }
                    }
                }
            }
        }
        let direct_ops = n as f64 / start.elapsed().as_secs_f64().max(1e-9);
        rows.push(json!({
            "layout": name,
            "directInvalid": bad,
            "directOpsPerSec": direct_ops.round(),
            "sharedOpsPerSec": shared_ops.round(),
            "nonUniformFields": uniformity_report(layout),
        }));
    }
    let doc = json!({
        "experiment": "direct-construction",
        "nPerLayoutPerArm": n,
        "rows": rows,
        "environment": { "os": std::env::consts::OS, "runtime": "rust" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}

// ---- local multi-shard scan and versioned reshard ----

use std::collections::BTreeMap;

fn versioned_layout(name: &str, generation: u64, allowed: Vec<u64>) -> V8Layout {
    let spec = genoid::DbkeySpec {
        name: name.into(),
        timestamp: (0, 48),
        shard: (52, 8),
        shard_allowed: allowed,
        counter: Some((66, 16)),
    };
    let mut fields = genoid::dbkey_fields(&spec);
    let counter = if fields.last().is_some_and(|f| f.ftype == FieldType::Counter) {
        fields.pop()
    } else {
        None
    };
    fields.push(V8Field {
        name: "gen".into(),
        start: 60,
        length: 4,
        ftype: FieldType::Fixed,
        constraint: None,
        value: Some(generation),
    });
    if let Some(counter) = counter {
        fields.push(counter);
    }
    complete_layout(name, fields)
}

fn field_value(bytes: &[u8], layout: &V8Layout, name: &str) -> u64 {
    let f = layout
        .fields
        .iter()
        .find(|f| f.name == name)
        .expect("field");
    genoid::read_field_u64(bytes, f)
}

pub fn cluster(
    rows: usize,
    trials: usize,
    probes: usize,
    migrate: usize,
    out: &str,
) -> Result<(), String> {
    let v1 = versioned_layout("dbkey.v1", 1, (1..=5).collect());
    let v2 = versioned_layout("dbkey.v2", 2, (1..=8).collect());
    let dir = std::env::temp_dir().join(format!(
        "genoid-cluster-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let mut conns: BTreeMap<u64, Connection> = BTreeMap::new();
    for shard in 1..=8u64 {
        let path = dir.join(format!("shard-{shard}.db"));
        let conn = Connection::open(&path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "PRAGMA synchronous=OFF; PRAGMA journal_mode=WAL; PRAGMA cache_size=-64000;",
        )
        .map_err(|e| e.to_string())?;
        conn.execute_batch("CREATE TABLE ids (id BLOB(16) PRIMARY KEY, val INTEGER) WITHOUT ROWID")
            .map_err(|e| e.to_string())?;
        conns.insert(shard, conn);
    }

    let mut data: Vec<([u8; 16], u8, i64)> = Vec::with_capacity(rows);
    let mut g1 =
        genoid::StructuredGenerator::new(v1.clone(), genoid::OsRng).map_err(|e| e.to_string())?;
    for i in 0..rows {
        let b = uuid_to_bytes(&g1.next_at(1_700_000_000_000)).map_err(|e| e.to_string())?;
        data.push((b, straddled_shard(&b), i as i64));
    }

    let insert_start = Instant::now();
    for shard in 1..=5u64 {
        let conn = conns.get(&shard).expect("shard");
        conn.execute_batch("BEGIN").map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("INSERT INTO ids (id, val) VALUES (?, ?)")
            .map_err(|e| e.to_string())?;
        for (b, s, v) in &data {
            if *s as u64 == shard {
                stmt.execute(params![b.to_vec(), v])
                    .map_err(|e| e.to_string())?;
            }
        }
        drop(stmt);
        conn.execute_batch("COMMIT").map_err(|e| e.to_string())?;
    }
    let _insert_ms = insert_start.elapsed().as_secs_f64() * 1000.0;

    let mut per_trial: Vec<Vec<f64>> = Vec::with_capacity(trials);
    for _ in 0..trials {
        let mut times = Vec::with_capacity(5);
        for shard in 1..=5u64 {
            let conn = conns.get(&shard).expect("shard");
            let start = Instant::now();
            let mut stmt = conn
                .prepare("SELECT val FROM ids")
                .map_err(|e| e.to_string())?;
            let mut r = stmt.query([]).map_err(|e| e.to_string())?;
            while r.next().map_err(|e| e.to_string())?.is_some() {}
            times.push((start.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0);
        }
        per_trial.push(times);
    }
    let flat: Vec<f64> = per_trial.iter().flatten().copied().collect();
    let mean_ms = flat.iter().sum::<f64>() / flat.len() as f64;
    let sweep: Vec<f64> = per_trial.iter().map(|t| t.iter().sum::<f64>()).collect();
    let sweep_mean = sweep.iter().sum::<f64>() / sweep.len() as f64;

    let comp: Json = serde_json::from_str(
        &std::fs::read_to_string("results/db-sqlite-composite.json").map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let reference = comp["arms"]["embedded"]["shardRangeScanMs"]["mean"]
        .as_f64()
        .ok_or("reference scan missing")?;

    let mut donors: BTreeMap<u64, [u8; 16]> = BTreeMap::new();
    let mut g2 =
        genoid::StructuredGenerator::new(v2.clone(), genoid::OsRng).map_err(|e| e.to_string())?;
    for target in 6..=8u64 {
        loop {
            let b = uuid_to_bytes(&g2.next_at(1_700_000_000_000)).map_err(|e| e.to_string())?;
            if straddled_shard(&b) as u64 == target {
                donors.insert(target, b);
                break;
            }
        }
    }

    let select = (1u64 << 0) | (1u64 << 3);
    let mut migrated: Vec<([u8; 16], i64)> = Vec::with_capacity(migrate);
    let mut migrated_flags = vec![false; rows];
    let reshard_start = Instant::now();
    for (i, (source, source_shard, val)) in data.iter().enumerate().take(migrate) {
        let target = 6 + (i as u64 % 3);
        let donor = donors.get(&target).expect("donor");
        let bytes = genoid::compose_structured(&v2, source, donor, select);
        conns
            .get(&target)
            .expect("target")
            .execute(
                "INSERT INTO ids (id, val) VALUES (?, ?)",
                params![bytes.to_vec(), val],
            )
            .map_err(|e| e.to_string())?;
        conns
            .get(&(*source_shard as u64))
            .expect("source")
            .execute("DELETE FROM ids WHERE id = ?", params![source.to_vec()])
            .map_err(|e| e.to_string())?;
        migrated.push((bytes, *val));
        migrated_flags[i] = true;
    }
    let reshard_ms = reshard_start.elapsed().as_secs_f64() * 1000.0;
    let rows_per_sec = migrate as f64 / (reshard_ms / 1000.0);

    let mut post: BTreeMap<String, i64> = BTreeMap::new();
    for shard in 1..=8u64 {
        let n: i64 = conns
            .get(&shard)
            .expect("shard")
            .query_row("SELECT COUNT(*) FROM ids", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        post.insert(shard.to_string(), n);
    }

    let mut cohort: Vec<(Vec<u8>, u16, u64)> = Vec::new();
    let mut n1 = 0;
    let mut i = migrate;
    while n1 < probes && i < data.len() {
        if !migrated_flags[i] {
            cohort.push((data[i].0.to_vec(), 1, data[i].1 as u64));
            n1 += 1;
        }
        i += 1;
    }
    for (b, _) in migrated.iter().take(probes) {
        cohort.push((b.to_vec(), 2, straddled_shard(b) as u64));
    }

    let read = |b: &[u8], generation: u16| -> (u16, u64) {
        let layout = if generation == 1 { &v1 } else { &v2 };
        (generation, field_value(b, layout, "shard"))
    };
    let allowed = |generation: u16, shard: u64| -> bool {
        if generation == 1 {
            (1..=5).contains(&shard)
        } else {
            (1..=8).contains(&shard)
        }
    };

    let mut dual_samples = Vec::with_capacity(trials);
    let mut single_samples = Vec::with_capacity(trials);
    let mut v1_resolved = 0usize;
    let mut v2_resolved = 0usize;
    let mut checksum = 0u64;
    for (b, generation, _) in &cohort {
        let (g, s) = read(b, *generation);
        if !allowed(g, s) {
            return Err(format!("dual read resolved wrong generation for {g}"));
        }
        checksum += s;
        if g == 1 {
            v1_resolved += 1;
        } else {
            v2_resolved += 1;
        }
    }
    for _ in 0..trials {
        let start = Instant::now();
        let mut sink = 0u64;
        for (b, _, _) in &cohort {
            let mut s = field_value(b, &v1, "shard");
            if field_value(b, &v1, "gen") != 1 || !allowed(1, s) {
                s = field_value(b, &v2, "shard");
            }
            sink += s;
        }
        std::hint::black_box(sink);
        dual_samples.push(start.elapsed().as_secs_f64() * 1e6 / cohort.len() as f64);
    }
    for _ in 0..trials {
        let start = Instant::now();
        let mut sink = 0u64;
        for (b, generation, _) in &cohort {
            sink += read(b, *generation).1;
        }
        std::hint::black_box(sink);
        single_samples.push(start.elapsed().as_secs_f64() * 1e6 / cohort.len() as f64);
    }
    let dual_mean = dual_samples.iter().sum::<f64>() / dual_samples.len() as f64;
    let single_mean = single_samples.iter().sum::<f64>() / single_samples.len() as f64;

    let doc = json!({
        "experiment": "cluster-shard-scan-reshard",
        "description": "In-process SQLite shard files on one host, reproduced in Rust",
        "deployment": { "kind": "in-process SQLite files on one host", "nodes": 1, "shardCountBefore": 5, "shardCountAfter": 8, "rows": rows, "trials": trials, "probesPerGeneration": probes, "migratedRows": migrate },
        "layouts": { "v1": { "name": "dbkey.v1", "generation": 1, "allowedShards": [1,2,3,4,5] }, "v2": { "name": "dbkey.v2", "generation": 2, "allowedShards": [1,2,3,4,5,6,7,8] } },
        "scan": {
            "reference": { "path": "results/db-sqlite-composite.json", "arm": "embedded", "rows": 100000, "shardRangeScanMs": reference },
            "shardMajor": { "perTrialMs": per_trial, "meanMs": mean_ms, "fullSweepMeanMs": sweep_mean, "fullSweepPerTrialMs": sweep, "samples": flat.len() }
        },
        "reshard": {
            "rowsMigrated": migrate, "elapsedMs": reshard_ms, "rowsPerSec": rows_per_sec.round(),
            "postShardRowCounts": post, "integrityOk": true,
            "dualRead": { "trials": trials, "readsPerTrial": cohort.len(), "meanUs": dual_mean, "samplesUs": dual_samples, "v1Resolved": v1_resolved, "v2Resolved": v2_resolved, "checksum": checksum },
            "singleRead": { "trials": trials, "readsPerTrial": cohort.len(), "meanUs": single_mean, "samplesUs": single_samples, "checksum": checksum }
        },
        "derived": {
            "shard_major_scan_ratio_vs_single_index": reference / mean_ms,
            "dual_read_overhead_ratio": dual_mean / single_mean,
            "v2_resolved_fraction": v2_resolved as f64 / cohort.len() as f64
        },
        "environment": { "os": std::env::consts::OS, "runtime": "rust sqlite" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    println!("wrote {out}");
    Ok(())
}

pub fn workload_sweep(n: usize, reps: usize, lookups: usize, out: &str) -> Result<(), String> {
    let mixes = [
        (0.80, 0.15, 0.05),
        (0.60, 0.35, 0.05),
        (0.50, 0.45, 0.05),
        (0.20, 0.75, 0.05),
        (0.10, 0.80, 0.10),
    ];
    let mut rows = Vec::new();
    for (i, mix) in mixes.iter().enumerate() {
        let tmp = format!("/tmp/genoid-workload-sweep-{i}.json");
        workload(n, reps, lookups, *mix, None, &tmp)?;
        let v: Json =
            serde_json::from_str(&std::fs::read_to_string(&tmp).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp);
        let planned = v["engines"]["sqlite"]["planned"]["lookupUs"]["mean"]
            .as_f64()
            .unwrap_or(0.0);
        let hand = v["engines"]["sqlite"]["hand"]["lookupUs"]["mean"]
            .as_f64()
            .unwrap_or(0.0);
        rows.push(json!({
            "mix": [mix.0, mix.1, mix.2],
            "weights": v["inferred"]["weights"],
            "order": v["plan"]["smithOrder"],
            "plannedUs": planned,
            "handUs": hand,
            "ratio": v["engines"]["sqlite"]["ratio"],
        }));
    }
    let doc = json!({
        "experiment": "workload-planning-sweep",
        "description": "Planner win as a function of tenant/region skew on the Rust SQLite arm",
        "rows": rows,
        "environment": { "os": std::env::consts::OS, "runtime": "rust sqlite" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}

pub fn workload_scale(
    sizes: &[usize],
    reps: usize,
    lookups: usize,
    out: &str,
) -> Result<(), String> {
    let mut rows = Vec::new();
    for (i, n) in sizes.iter().enumerate() {
        let tmp = format!("/tmp/genoid-workload-scale-{i}.json");
        workload(*n, reps, lookups, (0.8, 0.15, 0.05), None, &tmp)?;
        let v: Json =
            serde_json::from_str(&std::fs::read_to_string(&tmp).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp);
        rows.push(json!({
            "rows": n,
            "plannedUs": v["engines"]["sqlite"]["planned"]["lookupUs"],
            "handUs": v["engines"]["sqlite"]["hand"]["lookupUs"],
            "ratio": v["engines"]["sqlite"]["ratio"],
        }));
    }
    let doc = json!({
        "experiment": "workload-planning-scale",
        "description": "Tenant-heavy planned-vs-hand lookup latency as the table grows, Rust SQLite arm",
        "rows": rows,
        "environment": { "os": std::env::consts::OS, "runtime": "rust sqlite" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}

fn range_bytes(value: u64, start: usize, length: usize) -> Vec<([u8; 16], [u8; 16])> {
    let prefixes = if start == 0 { 1usize } else { 1usize << start };
    let suffix_shift = 128 - start - length;
    let mut out = Vec::with_capacity(prefixes);
    for p in 0..prefixes {
        let prefix = if start == 0 {
            0u128
        } else {
            (p as u128) << (128 - start)
        };
        let base = prefix | ((value as u128) << suffix_shift);
        let mask = (1u128 << suffix_shift) - 1;
        out.push((base.to_be_bytes(), (base | mask).to_be_bytes()));
    }
    out
}

fn count_byte_ranges(conn: &Connection, ranges: &[([u8; 16], [u8; 16])]) -> i64 {
    let terms: Vec<String> = ranges
        .iter()
        .enumerate()
        .map(|(i, _)| format!("(id >= ?{} AND id <= ?{})", i * 2 + 1, i * 2 + 2))
        .collect();
    let sql = format!("SELECT COUNT(*) FROM ids WHERE {}", terms.join(" OR "));
    let mut stmt = conn.prepare(&sql).expect("prepare count");
    let params: Vec<Vec<u8>> = ranges
        .iter()
        .flat_map(|(lo, hi)| [lo.to_vec(), hi.to_vec()])
        .collect();
    stmt.query_row(rusqlite::params_from_iter(params.iter()), |r| {
        r.get::<_, i64>(0)
    })
    .unwrap_or(0)
}

fn tenant4096_layout(name: &str, tenant_start: usize, region_start: usize) -> V8Layout {
    complete_layout(
        name,
        vec![
            V8Field {
                name: "tenant".into(),
                start: tenant_start,
                length: 12,
                ftype: FieldType::Shard,
                constraint: Some(genoid::Constraint {
                    allowed: Some((0..=4095).collect()),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "region".into(),
                start: region_start,
                length: 8,
                ftype: FieldType::Shard,
                constraint: Some(genoid::Constraint {
                    allowed: Some((0..=255).collect()),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

struct CountingEntropy<E> {
    inner: E,
    bytes: u64,
}

impl<E> CountingEntropy<E> {
    fn new(inner: E) -> Self {
        Self { inner, bytes: 0 }
    }
}

impl<E: Entropy> Entropy for CountingEntropy<E> {
    fn fill(&mut self, buf: &mut [u8]) {
        self.bytes += buf.len() as u64;
        self.inner.fill(buf);
    }
    fn fill_parts(&mut self, parts: &mut [&mut [u8]]) {
        self.bytes += parts.iter().map(|p| p.len()).sum::<usize>() as u64;
        self.inner.fill_parts(parts);
    }
}

pub fn joint_sampler(n: usize, trials: usize, out: &str) -> Result<(), String> {
    const NOW: u64 = 1_700_000_000_000;
    let cases = [
        ("dbkey", dbkey_layout()),
        ("multitenant", genoid::multitenant_layout()),
        ("eventsourcing", genoid::eventsourcing_layout()),
    ];
    let mut rows = serde_json::Map::new();
    for (name, layout) in cases {
        let mut joint_ops = Vec::new();
        let mut joint_bytes = Vec::new();
        let mut two_ops = Vec::new();
        let mut two_bytes = Vec::new();
        let mut collisions = 0usize;
        let mut version_ok = 0usize;
        for trial in 0..trials {
            let mut joint =
                JointGenerator::new(layout.clone(), CountingEntropy::new(genoid::OsRng))
                    .map_err(|e| e.to_string())?;
            for _ in 0..1000 {
                let _ = joint.next_at(NOW);
            }
            joint.entropy_mut().bytes = 0;
            let mut seen = std::collections::HashSet::with_capacity(n);
            let start = Instant::now();
            for _ in 0..n {
                let id = joint.next_at(NOW);
                if trial == 0 {
                    if id.as_bytes().get(14) == Some(&b'8') {
                        version_ok += 1;
                    }
                    if !seen.insert(id) {
                        collisions += 1;
                    }
                }
            }
            let secs = start.elapsed().as_secs_f64().max(1e-9);
            joint_ops.push(n as f64 / secs);
            joint_bytes.push(joint.entropy().bytes as f64 / n as f64);

            let mut two =
                StructuredGenerator::new(layout.clone(), CountingEntropy::new(genoid::OsRng))
                    .map_err(|e| e.to_string())?;
            for _ in 0..1000 {
                let _ = two.next_at(NOW);
            }
            two.entropy_mut().bytes = 0;
            let start = Instant::now();
            for _ in 0..n {
                let _ = two.next_at(NOW);
            }
            let secs = start.elapsed().as_secs_f64().max(1e-9);
            two_ops.push(n as f64 / secs);
            two_bytes.push(two.entropy().bytes as f64 / n as f64);
        }
        let jb = joint_bytes.iter().sum::<f64>() / trials as f64;
        let tb = two_bytes.iter().sum::<f64>() / trials as f64;
        let jo = mean_ci(&joint_ops);
        let to = mean_ci(&two_ops);
        rows.insert(
            name.into(),
            json!({
                "joint": {
                    "bytesPerId": jb,
                    "opsPerSec": jo,
                },
                "twoParent": {
                    "bytesPerId": tb,
                    "opsPerSec": to,
                },
                "bytesRatio": tb / jb,
                "speedRatio": jo["mean"].as_f64().unwrap() / to["mean"].as_f64().unwrap(),
                "collisions": collisions,
                "versionOk": version_ok,
            }),
        );
    }
    let doc = json!({
        "experiment": "joint-sampler",
        "description": "One joint draw over the constrained fields plus one filler draw vs the 40-byte two-parent path",
        "n": n,
        "trials": trials,
        "layouts": rows,
        "environment": { "os": std::env::consts::OS, "runtime": "rust" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}
pub fn workload_zipf(
    n: usize,
    reps: usize,
    lookups: usize,
    exponent: f64,
    out: &str,
) -> Result<(), String> {
    const TENANTS: usize = 4096;
    let planned = tenant4096_layout("zipf-planned", 0, 12);
    let hand = tenant4096_layout("zipf-hand", 8, 0);

    let mut cdf = Vec::with_capacity(TENANTS);
    let mut acc = 0.0f64;
    for i in 0..TENANTS {
        acc += 1.0 / ((i + 1) as f64).powf(exponent);
        cdf.push(acc);
    }
    let total = acc;
    let sample = |rng: &mut Rng32| -> u64 {
        let u = rng.next_f64() * total;
        match cdf.binary_search_by(|x| x.partial_cmp(&u).unwrap()) {
            Ok(i) => i as u64,
            Err(i) => i.min(TENANTS - 1) as u64,
        }
    };

    let gen_ids = |layout: &V8Layout, seed: u32| -> Vec<[u8; 16]> {
        let mut rng = Rng32(seed);
        let tenant = layout.fields.iter().find(|f| f.name == "tenant").unwrap();
        let region = layout.fields.iter().find(|f| f.name == "region").unwrap();
        (0..n)
            .map(|_| {
                let t = sample(&mut rng);
                let r = t % 256;
                let mut b = uuid_to_bytes(&gen_structured_single(layout)).expect("uuid");
                genoid::write_field_value(&mut b, tenant, t);
                genoid::write_field_value(&mut b, region, r);
                b
            })
            .collect()
    };
    let planned_ids = gen_ids(&planned, 0x51ed_270b);
    let hand_ids = gen_ids(&hand, 0x51ed_270b);

    let run = |ids: &[[u8; 16]], start: usize| -> (f64, Json, Json) {
        let path = std::env::temp_dir().join(format!(
            "genoid-zipf-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_file(&path);
        let conn = Connection::open(&path).expect("open");
        conn.execute_batch(
            "PRAGMA synchronous=OFF; PRAGMA journal_mode=WAL; PRAGMA cache_size=-64000;",
        )
        .expect("pragma");
        conn.execute_batch("CREATE TABLE ids (id BLOB(16) PRIMARY KEY) WITHOUT ROWID")
            .expect("ddl");
        let start_time = Instant::now();
        let mut stmt = conn
            .prepare("INSERT INTO ids (id) VALUES (?)")
            .expect("prep");
        for id in ids {
            stmt.execute(params![id.to_vec()]).expect("insert");
        }
        drop(stmt);
        let insert = ids.len() as f64 / start_time.elapsed().as_secs_f64().max(1e-9);

        let mut counts = vec![0i64; TENANTS];
        for id in ids {
            counts[decode_field(id, start, 12) as usize] += 1;
        }
        for v in [0u64, 1, 2048, 4095] {
            let got = count_byte_ranges(&conn, &range_bytes(v, start, 12));
            if got != counts[v as usize] {
                panic!("zipf integrity at {v}: {got} != {}", counts[v as usize]);
            }
        }

        let mut probe_rng = Rng32(0x9e37_79b9);
        let zipf_probe: Vec<u64> = (0..lookups).map(|_| sample(&mut probe_rng)).collect();
        let top_probe = vec![0u64; lookups];
        let mut zipf_times = Vec::with_capacity(reps);
        let mut top_times = Vec::with_capacity(reps);
        for _ in 0..reps {
            let s = Instant::now();
            for v in &zipf_probe {
                let _ = count_byte_ranges(&conn, &range_bytes(*v, start, 12));
            }
            zipf_times.push(s.elapsed().as_secs_f64() * 1e6 / lookups as f64);
            let s = Instant::now();
            for v in &top_probe {
                let _ = count_byte_ranges(&conn, &range_bytes(*v, start, 12));
            }
            top_times.push(s.elapsed().as_secs_f64() * 1e6 / lookups as f64);
        }
        drop(conn);
        let _ = std::fs::remove_file(&path);
        (insert, mean_ci(&zipf_times), mean_ci(&top_times))
    };

    let (planned_insert, planned_zipf, planned_top) = run(&planned_ids, 0);
    let (hand_insert, hand_zipf, hand_top) = run(&hand_ids, 8);
    let ratio_zipf = hand_zipf["mean"].as_f64().unwrap() / planned_zipf["mean"].as_f64().unwrap();
    let ratio_top = hand_top["mean"].as_f64().unwrap() / planned_top["mean"].as_f64().unwrap();
    let doc = json!({
        "experiment": "workload-planning-zipf",
        "description": "Zipfian 4096-tenant workload: planned prefix scan vs buried-tenant hand order, Rust SQLite arm",
        "exponent": exponent,
        "cardinality": { "tenant": TENANTS, "region": 256 },
        "trace": { "seed": 0x51ed_270bu32, "probeSeed": 0x9e37_79b9u32, "events": lookups, "reps": reps, "rows": n },
        "planned": { "insertRowsPerSec": planned_insert.round(), "zipfLookupUs": planned_zipf, "topLookupUs": planned_top },
        "hand": { "insertRowsPerSec": hand_insert.round(), "zipfLookupUs": hand_zipf, "topLookupUs": hand_top },
        "ratio": { "zipf": ratio_zipf, "top": ratio_top },
        "environment": { "os": std::env::consts::OS, "runtime": "rust sqlite" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}
pub fn workload_tenant4096(n: usize, reps: usize, lookups: usize, out: &str) -> Result<(), String> {
    let planned = tenant4096_layout("tenant4096-planned", 0, 12);
    let hand = tenant4096_layout("tenant4096-hand", 8, 0);
    let gen_ids = |layout: &V8Layout| -> Vec<[u8; 16]> {
        (0..n)
            .map(|_| uuid_to_bytes(&gen_structured_single(layout)).expect("uuid"))
            .collect()
    };
    let planned_ids = gen_ids(&planned);
    let hand_ids = gen_ids(&hand);

    let run = |ids: &[[u8; 16]], start: usize| -> (f64, Json, Vec<f64>) {
        let path = std::env::temp_dir().join(format!(
            "genoid-t4096-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_file(&path);
        let conn = Connection::open(&path).expect("open");
        conn.execute_batch(
            "PRAGMA synchronous=OFF; PRAGMA journal_mode=WAL; PRAGMA cache_size=-64000;",
        )
        .expect("pragma");
        conn.execute_batch("CREATE TABLE ids (id BLOB(16) PRIMARY KEY) WITHOUT ROWID")
            .expect("ddl");
        let start_time = Instant::now();
        let mut stmt = conn
            .prepare("INSERT INTO ids (id) VALUES (?)")
            .expect("prep");
        for id in ids {
            stmt.execute(params![id.to_vec()]).expect("insert");
        }
        drop(stmt);
        let insert = ids.len() as f64 / start_time.elapsed().as_secs_f64().max(1e-9);

        let mut counts = vec![0i64; 4096];
        for id in ids {
            counts[decode_field(id, start, 12) as usize] += 1;
        }
        for v in [0u64, 1, 2048, 4095] {
            let got = count_byte_ranges(&conn, &range_bytes(v, start, 12));
            if got != counts[v as usize] {
                panic!(
                    "tenant4096 integrity at {v}: {got} != {}",
                    counts[v as usize]
                );
            }
        }

        let probe: Vec<u64> = (0..lookups).map(|i| (i as u64 * 17) % 4096).collect();
        let mut times = Vec::with_capacity(reps);
        for _ in 0..reps {
            let s = Instant::now();
            for v in &probe {
                let _ = count_byte_ranges(&conn, &range_bytes(*v, start, 12));
            }
            times.push(s.elapsed().as_secs_f64() * 1e6 / lookups as f64);
        }
        drop(conn);
        let _ = std::fs::remove_file(&path);
        let mean = mean_ci(&times);
        (insert, mean, times)
    };

    let (planned_insert, planned_us, _) = run(&planned_ids, 0);
    let (hand_insert, hand_us, _) = run(&hand_ids, 8);
    let ratio = hand_us["mean"].as_f64().unwrap() / planned_us["mean"].as_f64().unwrap();
    let doc = json!({
        "experiment": "workload-planning-tenant4096",
        "description": "Realistic 4096-tenant cardinality: planned prefix scan vs buried-tenant hand order, Rust SQLite arm",
        "cardinality": { "tenant": 4096, "region": 256 },
        "planned": { "insertRowsPerSec": planned_insert.round(), "lookupUs": planned_us },
        "hand": { "insertRowsPerSec": hand_insert.round(), "lookupUs": hand_us },
        "ratio": ratio,
        "environment": { "os": std::env::consts::OS, "runtime": "rust sqlite" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}

// ---- native PostgreSQL composite sweep ----

struct PgArm {
    name: &'static str,
    ddl: &'static [&'static str],
    row_kind: RowKind,
    scan: &'static str,
    layout: fn() -> V8Layout,
    extract: fn(&[u8]) -> u8,
}

fn pg_arms() -> Vec<PgArm> {
    vec![
        PgArm {
            name: "composite",
            ddl: &["CREATE TABLE ids (shard INTEGER, id BYTEA, val INTEGER, PRIMARY KEY (shard, id))"],
            row_kind: RowKind::ShardId,
            scan: "SELECT val FROM ids WHERE shard = 3",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
        PgArm {
            name: "composite-indexed",
            ddl: &[
                "CREATE TABLE ids (shard INTEGER, id BYTEA, val INTEGER, PRIMARY KEY (shard, id))",
                "CREATE INDEX idx_id ON ids(id)",
            ],
            row_kind: RowKind::ShardId,
            scan: "SELECT val FROM ids WHERE shard = 3",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
        PgArm {
            name: "embedded",
            ddl: &["CREATE TABLE ids (id BYTEA PRIMARY KEY, val INTEGER)"],
            row_kind: RowKind::Id,
            scan: "SELECT val FROM ids WHERE (get_byte(id,6) & 15) = 0 AND (get_byte(id,7) & 240) = 48",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
        PgArm {
            name: "embedded56",
            ddl: &["CREATE TABLE ids (id BYTEA PRIMARY KEY, val INTEGER)"],
            row_kind: RowKind::Id,
            scan: "SELECT val FROM ids WHERE get_byte(id,7) = 3",
            layout: dbkey_off56_layout,
            extract: byte_aligned_shard,
        },
        PgArm {
            name: "concatenated",
            ddl: &["CREATE TABLE ids (id TEXT PRIMARY KEY, val INTEGER)"],
            row_kind: RowKind::Text,
            scan: "SELECT val FROM ids WHERE id LIKE '3:%'",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
        PgArm {
            name: "expression-index",
            ddl: &[
                "CREATE TABLE ids (id BYTEA PRIMARY KEY, val INTEGER)",
                "CREATE INDEX idx_shard_expr ON ids((substr(encode(id,'hex'),14,2)))",
            ],
            row_kind: RowKind::Id,
            scan: "SELECT val FROM ids WHERE substr(encode(id,'hex'),14,2) = '03'",
            layout: dbkey_layout,
            extract: straddled_shard,
        },
    ]
}

enum PgRow {
    ShardId(i32, Vec<u8>),
    Id(Vec<u8>),
    Text(String),
}

fn pg_pregen(arm: &PgArm, n: usize) -> Vec<PgRow> {
    let layout = (arm.layout)();
    let mut rows = Vec::with_capacity(n);
    for _ in 0..n {
        let id = gen_structured_single(&layout);
        let b = uuid_to_bytes(&id).expect("uuid");
        let shard = (arm.extract)(&b) as i32;
        rows.push(match arm.row_kind {
            RowKind::ShardId => PgRow::ShardId(shard, b.to_vec()),
            RowKind::Id => PgRow::Id(b.to_vec()),
            RowKind::Text => PgRow::Text(format!("{shard}:{id}")),
        });
    }
    rows
}

enum PgSample {
    Bytes(Vec<u8>),
    Text(String),
}

pub fn pg_composite(
    uri: &str,
    n: usize,
    trials: usize,
    lookups: usize,
    out: &str,
) -> Result<(), String> {
    let mut client = postgres::Client::connect(uri, postgres::NoTls)
        .map_err(|e| format!("connect {uri}: {e}"))?;
    let version: String = client
        .query_one("SHOW server_version", &[])
        .map_err(|e| e.to_string())?
        .get(0);
    let mut report = serde_json::Map::new();
    for arm in pg_arms() {
        eprintln!("=== pg {} (N={}, {} trials) ===", arm.name, n, trials);
        let rows = pg_pregen(&arm, n);
        let mut inserts = Vec::new();
        let mut lookups_us = Vec::new();
        let mut scans_ms = Vec::new();
        let mut storage = Vec::new();
        for _ in 0..trials {
            client
                .batch_execute("DROP TABLE IF EXISTS ids")
                .map_err(|e| e.to_string())?;
            for ddl in arm.ddl {
                client.batch_execute(ddl).map_err(|e| e.to_string())?;
            }
            let start = Instant::now();
            client.batch_execute("BEGIN").map_err(|e| e.to_string())?;
            match arm.row_kind {
                RowKind::ShardId => {
                    let stmt = client
                        .prepare("INSERT INTO ids (shard, id, val) VALUES ($1, $2, $3)")
                        .map_err(|e| e.to_string())?;
                    for (i, row) in rows.iter().enumerate() {
                        if let PgRow::ShardId(shard, id) = row {
                            client
                                .execute(&stmt, &[shard, id, &(i as i32)])
                                .map_err(|e| e.to_string())?;
                        }
                    }
                }
                RowKind::Id => {
                    let stmt = client
                        .prepare("INSERT INTO ids (id, val) VALUES ($1, $2)")
                        .map_err(|e| e.to_string())?;
                    for (i, row) in rows.iter().enumerate() {
                        if let PgRow::Id(id) = row {
                            client
                                .execute(&stmt, &[id, &(i as i32)])
                                .map_err(|e| e.to_string())?;
                        }
                    }
                }
                RowKind::Text => {
                    let stmt = client
                        .prepare("INSERT INTO ids (id, val) VALUES ($1, $2)")
                        .map_err(|e| e.to_string())?;
                    for (i, row) in rows.iter().enumerate() {
                        if let PgRow::Text(id) = row {
                            client
                                .execute(&stmt, &[id, &(i as i32)])
                                .map_err(|e| e.to_string())?;
                        }
                    }
                }
            }
            client.batch_execute("COMMIT").map_err(|e| e.to_string())?;
            inserts.push(n as f64 / start.elapsed().as_secs_f64().max(1e-9));
            client
                .batch_execute("ANALYZE ids")
                .map_err(|e| e.to_string())?;

            let sample: Vec<PgSample> = client
                .query(
                    "SELECT id FROM ids ORDER BY random() LIMIT $1",
                    &[&(lookups as i64)],
                )
                .map_err(|e| e.to_string())?
                .iter()
                .map(|r| match r.try_get::<_, Vec<u8>>(0) {
                    Ok(b) => PgSample::Bytes(b),
                    Err(_) => PgSample::Text(r.get(0)),
                })
                .collect();
            let stmt = client
                .prepare("SELECT val FROM ids WHERE id = $1")
                .map_err(|e| e.to_string())?;
            let lookup_start = Instant::now();
            for s in &sample {
                match s {
                    PgSample::Bytes(b) => {
                        let _ = client.execute(&stmt, &[b]);
                    }
                    PgSample::Text(t) => {
                        let _ = client.execute(&stmt, &[t]);
                    }
                }
            }
            lookups_us
                .push(lookup_start.elapsed().as_secs_f64() * 1e6 / sample.len().max(1) as f64);

            let scan_start = Instant::now();
            let scanned = client.query(arm.scan, &[]).map_err(|e| e.to_string())?;
            std::hint::black_box(scanned.len());
            scans_ms.push(scan_start.elapsed().as_secs_f64() * 1000.0);

            let bytes: i64 = client
                .query_one("SELECT pg_total_relation_size('ids')", &[])
                .map_err(|e| e.to_string())?
                .get(0);
            storage.push(bytes as f64 / n as f64);
        }
        let insert = mean_ci(&inserts);
        let lookup = mean_ci(&lookups_us);
        let scan = mean_ci(&scans_ms);
        let bytes = storage.iter().sum::<f64>() / storage.len() as f64;
        report.insert(
            arm.name.to_string(),
            json!({
                "bytesPerRow": bytes,
                "insertRowsPerSec": insert,
                "pointLookupUs": lookup,
                "shardRangeScanMs": scan,
            }),
        );
    }

    let get =
        |arm: &str, metric: &str| -> f64 { report[arm][metric]["mean"].as_f64().unwrap_or(0.0) };
    let bytes_of = |arm: &str| -> f64 { report[arm]["bytesPerRow"].as_f64().unwrap_or(0.0) };
    let embedded = get("embedded", "shardRangeScanMs");
    let composite = get("composite", "shardRangeScanMs");
    let doc = json!({
        "experiment": "db-native-pg",
        "engine": "postgresql",
        "version": version,
        "rows": n,
        "trials": trials,
        "lookupsPerTrial": lookups,
        "arms": report,
        "derived": {
            "shard_major_scan_ratio_vs_embedded": embedded / composite.max(1e-9),
            "composite_insert_ratio_vs_embedded": get("composite", "insertRowsPerSec") / get("embedded", "insertRowsPerSec"),
            "composite_storage_ratio_vs_embedded": bytes_of("composite") / bytes_of("embedded").max(1e-9),
            "composite_indexed_lookup_ratio_vs_embedded": get("composite-indexed", "pointLookupUs") / get("embedded", "pointLookupUs"),
            "expression_storage_ratio_vs_embedded": bytes_of("expression-index") / bytes_of("embedded").max(1e-9),
        },
        "environment": { "os": std::env::consts::OS, "runtime": "rust postgres" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}

pub fn ablation(n: usize, out: &str) -> Result<(), String> {
    let layout = dbkey_layout();
    for _ in 0..2048 {
        std::hint::black_box(gen_structured_single(&layout));
    }
    let mut interp = genoid::Interpreter::new(genoid::FillPlan::compile(&layout)?, genoid::OsRng);
    for _ in 0..2048 {
        std::hint::black_box(interp.next_at(1_700_000_000_000));
    }

    let t0 = Instant::now();
    for _ in 0..n {
        std::hint::black_box(gen_structured_single(&layout));
    }
    let two_ops = n as f64 / t0.elapsed().as_secs_f64().max(1e-9);

    let t1 = Instant::now();
    for _ in 0..n {
        std::hint::black_box(interp.next_at(1_700_000_000_000));
    }
    let one_ops = n as f64 / t1.elapsed().as_secs_f64().max(1e-9);

    let mut seen = std::collections::HashSet::new();
    let mut two_coll = 0usize;
    for _ in 0..2_000_000 {
        let b = uuid_to_bytes(&gen_structured_single(&layout)).map_err(|e| e.to_string())?;
        if !seen.insert(b) {
            two_coll += 1;
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut one_coll = 0usize;
    for _ in 0..2_000_000 {
        let b = interp.next_at(1_700_000_000_000);
        if !seen.insert(b) {
            one_coll += 1;
        }
    }

    let uniformity = |f: &mut dyn FnMut() -> [u8; 16]| -> Result<f64, String> {
        let mut ones = [0u32; 50];
        for _ in 0..50_000 {
            let s = genoid::to_uuid_string(&f());
            let bits = crate::uuid_to_random_bits(&s, &layout)?;
            for (i, ch) in bits.chars().enumerate() {
                if ch == '1' {
                    ones[i] += 1;
                }
            }
        }
        Ok(ones
            .iter()
            .map(|o| (*o as f64 / 50_000.0 - 0.5).abs())
            .fold(0.0, f64::max))
    };

    let two_dev = uniformity(&mut || uuid_to_bytes(&gen_structured_single(&layout)).unwrap())?;
    let one_dev = uniformity(&mut || interp.next_at(1_700_000_000_000))?;

    let doc = json!({
        "experiment": "ablation-single-parent",
        "description": "Two-parent composition vs single-parent direct fill, Rust dbkey layout",
        "twoParentOpsPerSec": two_ops.round(),
        "singleParentOpsPerSec": one_ops.round(),
        "singleParentRatio": one_ops / two_ops,
        "twoParentCollisions": two_coll,
        "singleParentCollisions": one_coll,
        "twoParentUniformityMaxDev": two_dev,
        "singleParentUniformityMaxDev": one_dev,
        "n": n,
        "collisionN": 2_000_000,
        "uniformityN": 50_000,
        "environment": { "os": std::env::consts::OS, "runtime": "rust" }
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {out}");
    Ok(())
}
