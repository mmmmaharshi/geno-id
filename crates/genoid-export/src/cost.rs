//! Fit and report the measured cost model.

use genoid::{
    expected_cost, plan_layout, plan_layout_with_cost, CostModel, FieldSpec, QueryKind, Role,
    Trace, TraceQuery, Workload,
};
use serde_json::{json, Value};

fn num(v: &Value, keys: &[&str]) -> Result<f64, String> {
    let mut cur = v;
    for k in keys {
        cur = cur.get(*k).ok_or_else(|| format!("missing key {k}"))?;
    }
    cur.as_f64()
        .ok_or_else(|| format!("not a number: {}", keys.join(".")))
}

/// Fit the position coefficients from results/db-sqlite-composite.json.
///
/// The embedded arm has the shard at bit 52; embedded56 moves it to bit 56.
/// Their difference gives the per-bit slope; composite (shard first) gives the
/// prefix range cost. PostgreSQL measurements are reported as a cross-check,
/// not used in the fit because the two engines have different absolute scales.
pub fn fit_from_sqlite_composite(path: &str) -> Result<CostModel, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let point52 = num(&v, &["arms", "embedded", "pointLookupUs", "mean"])?;
    let point56 = num(&v, &["arms", "embedded56", "pointLookupUs", "mean"])?;
    let range52 = num(&v, &["arms", "embedded", "shardRangeScanMs", "mean"])?;
    let range56 = num(&v, &["arms", "embedded56", "shardRangeScanMs", "mean"])?;
    let range_prefix = num(&v, &["arms", "composite", "shardRangeScanMs", "mean"])?;
    Ok(CostModel {
        point_prefix_us: point52,
        point_at_52_us: point52,
        point_slope_us_per_bit: (point56 - point52) / 4.0,
        range_prefix_ms: range_prefix,
        range_at_52_ms: range52,
        range_slope_ms_per_bit: (range56 - range52) / 4.0,
        ..CostModel::default()
    })
}

fn spec(name: &str, role: Role, cardinality: u64, weight: u64) -> FieldSpec {
    FieldSpec {
        name: name.into(),
        role,
        cardinality,
        width: None,
        weight,
    }
}

fn tenant_workload() -> Workload {
    Workload {
        fields: vec![
            spec("timestamp", Role::Timestamp, 0, 0),
            spec("tenant", Role::Lookup, 8, 7987),
            spec("region", Role::Lookup, 4, 1530),
            spec("counter", Role::Counter, 0, 0),
        ],
        n_ids: 200_000,
        collision_tau: 0.01,
    }
}

fn tenant_trace() -> Trace {
    Trace {
        queries: vec![
            TraceQuery {
                field: "tenant".into(),
                kind: QueryKind::Range,
                count: 1000,
                selectivity: 0.2,
            },
            TraceQuery {
                field: "region".into(),
                kind: QueryKind::Range,
                count: 200,
                selectivity: 0.5,
            },
        ],
    }
}

fn mixed_workload() -> Workload {
    Workload {
        fields: vec![
            spec("timestamp", Role::Timestamp, 0, 0),
            spec("point", Role::Lookup, 4, 1000),
            spec("range", Role::Lookup, 256, 200),
        ],
        n_ids: 1_000,
        collision_tau: 0.01,
    }
}

fn mixed_trace() -> Trace {
    Trace {
        queries: vec![
            TraceQuery {
                field: "point".into(),
                kind: QueryKind::Point,
                count: 1000,
                selectivity: 0.001,
            },
            TraceQuery {
                field: "range".into(),
                kind: QueryKind::Range,
                count: 200,
                selectivity: 0.2,
            },
        ],
    }
}

fn before_after(
    name: &str,
    workload: &Workload,
    trace: &Trace,
    model: &CostModel,
) -> Result<Value, String> {
    let smith = plan_layout(name, workload)?;
    let calibrated = plan_layout_with_cost(name, workload, trace, model)?;
    let smith_cost = expected_cost(&smith.layout, trace, model);
    let calibrated_cost = calibrated
        .report
        .expected_cost_ms
        .ok_or_else(|| "calibrated plan has no cost".to_string())?;
    Ok(json!({
        "trace": name,
        "smith": {
            "order": smith.report.order,
            "expectedCostMs": smith_cost,
        },
        "calibrated": {
            "order": calibrated.report.order,
            "expectedCostMs": calibrated_cost,
        },
        "improvementMs": smith_cost - calibrated_cost,
        "speedup": if calibrated_cost > 0.0 { smith_cost / calibrated_cost } else { 0.0 },
    }))
}

/// Fit from the archived SQLite composite measurements and emit the
/// before/after report used as the cost-model artifact.
pub fn cost_model_report(sqlite_path: &str, pg_path: &str) -> Result<String, String> {
    let model = fit_from_sqlite_composite(sqlite_path)?;
    let sqlite: Value = serde_json::from_str(
        &std::fs::read_to_string(sqlite_path).map_err(|e| format!("{sqlite_path}: {e}"))?,
    )
    .map_err(|e| format!("{sqlite_path}: {e}"))?;
    let pg: Value = serde_json::from_str(
        &std::fs::read_to_string(pg_path).map_err(|e| format!("{pg_path}: {e}"))?,
    )
    .map_err(|e| format!("{pg_path}: {e}"))?;

    let tenant = before_after("tenant_heavy", &tenant_workload(), &tenant_trace(), &model)?;
    let mixed = before_after(
        "mixed_point_range",
        &mixed_workload(),
        &mixed_trace(),
        &model,
    )?;

    let report = json!({
        "source": {
            "sqlite": sqlite_path,
            "postgres": pg_path,
        },
        "measured": {
            "sqlite_composite": {
                "embeddedPointUs": num(&sqlite, &["arms", "embedded", "pointLookupUs", "mean"])?,
                "embedded56PointUs": num(&sqlite, &["arms", "embedded56", "pointLookupUs", "mean"])?,
                "embeddedRangeMs": num(&sqlite, &["arms", "embedded", "shardRangeScanMs", "mean"])?,
                "embedded56RangeMs": num(&sqlite, &["arms", "embedded56", "shardRangeScanMs", "mean"])?,
                "compositePrefixRangeMs": num(&sqlite, &["arms", "composite", "shardRangeScanMs", "mean"])?,
            },
            "postgres": {
                "structuredPointP50": num(&pg, &["postgresql", "arms", "genoid_structured", "pointLookup", "p50"])?,
                "structuredRangeP50": num(&pg, &["postgresql", "arms", "genoid_structured", "rangeScan", "p50"])?,
                "shardfirstPointP50": num(&pg, &["postgresql", "arms", "genoid_shardfirst", "pointLookup", "p50"])?,
                "shardfirstRangeP50": num(&pg, &["postgresql", "arms", "genoid_shardfirst", "rangeScan", "p50"])?,
            }
        },
        "model": {
            "pointPrefixUs": model.point_prefix_us,
            "pointAt52Us": model.point_at_52_us,
            "pointSlopeUsPerBit": model.point_slope_us_per_bit,
            "rangePrefixMs": model.range_prefix_ms,
            "rangeAt52Ms": model.range_at_52_ms,
            "rangeSlopeMsPerBit": model.range_slope_ms_per_bit,
            "scanReferenceSelectivity": model.scan_reference_selectivity,
            "scanFloor": model.scan_floor,
        },
        "beforeAfter": [tenant, mixed],
    });
    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
}

fn read_bits(b: &[u8], start: usize, len: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..len {
        let p = start + i;
        let bit = (b[p / 8] >> (7 - (p % 8))) & 1;
        v = (v << 1) | bit as u64;
    }
    v
}

#[derive(Debug, Clone)]
struct Measurement {
    order: Vec<String>,
    point_us: f64,
    range_ms: f64,
    insert_rows_per_sec: f64,
    range_mode: &'static str,
    range_matches: usize,
}

impl Measurement {
    fn json(&self) -> Value {
        json!({
            "order": self.order,
            "pointUs": self.point_us,
            "rangeMs": self.range_ms,
            "insertRowsPerSec": self.insert_rows_per_sec,
            "rangeMode": self.range_mode,
            "rangeMatches": self.range_matches,
        })
    }
}

fn bench_plan(
    layout: &genoid::V8Layout,
    rows: usize,
    queries: usize,
) -> Result<Measurement, String> {
    use rusqlite::{params, Connection};
    use std::time::Instant;

    let rows = rows.max(1);
    let queries = queries.max(1);
    let range_start = layout
        .fields
        .iter()
        .find(|f| f.name == "range")
        .map(|f| f.start)
        .ok_or_else(|| "bench layout has no range field".to_string())?;
    let mut rng = genoid::SeededRng::new(0xDEADBEEF, 0x4F15F00D);
    let ids = genoid::gen_structured_many_seeded_at(layout, rows, 1_700_000_000_000, &mut rng);
    let blobs: Vec<[u8; 16]> = ids
        .iter()
        .map(|id| genoid::uuid_to_bytes(id).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;

    let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;
         CREATE TABLE t (id BLOB PRIMARY KEY) WITHOUT ROWID;",
    )
    .map_err(|e| e.to_string())?;

    let t0 = Instant::now();
    {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        {
            let mut stmt = tx
                .prepare("INSERT INTO t (id) VALUES (?1)")
                .map_err(|e| e.to_string())?;
            for b in &blobs {
                stmt.execute(params![&b[..]]).map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
    }
    let insert_rows_per_sec = rows as f64 / t0.elapsed().as_secs_f64();

    let t0 = Instant::now();
    for i in 0..queries {
        let b = &blobs[(i * 7919) % rows];
        let _: Vec<u8> = conn
            .query_row("SELECT id FROM t WHERE id = ?1", params![&b[..]], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?;
    }
    let point_us = t0.elapsed().as_secs_f64() * 1e6 / queries as f64;

    let mut matches = 0usize;
    let (range_ms, range_mode) = if range_start == 0 {
        let t0 = Instant::now();
        for i in 0..queries {
            let v = (i * 37 % 256) as u8;
            let mut lo = [0u8; 16];
            lo[0] = v;
            let n: i64 = if v == 255 {
                conn.query_row(
                    "SELECT count(*) FROM t WHERE id >= ?1",
                    params![&lo[..]],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?
            } else {
                let mut hi = [0u8; 16];
                hi[0] = v + 1;
                conn.query_row(
                    "SELECT count(*) FROM t WHERE id >= ?1 AND id < ?2",
                    params![&lo[..], &hi[..]],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?
            };
            matches += n as usize;
        }
        (
            t0.elapsed().as_secs_f64() * 1000.0 / queries as f64,
            "prefix-index",
        )
    } else {
        let t0 = Instant::now();
        let scans = queries.min(50);
        for i in 0..scans {
            let v = (i * 37 % 256) as u64;
            let mut stmt = conn
                .prepare("SELECT id FROM t")
                .map_err(|e| e.to_string())?;
            let iter = stmt
                .query_map([], |r| r.get::<_, Vec<u8>>(0))
                .map_err(|e| e.to_string())?;
            for row in iter {
                let b = row.map_err(|e| e.to_string())?;
                if b.len() >= 16 && read_bits(&b, range_start, 8) == v {
                    matches += 1;
                }
            }
        }
        (
            t0.elapsed().as_secs_f64() * 1000.0 / scans as f64,
            "full-scan",
        )
    };

    Ok(Measurement {
        order: layout
            .fields
            .iter()
            .filter(|f| !f.name.starts_with("rand_"))
            .map(|f| f.name.clone())
            .collect(),
        point_us,
        range_ms,
        insert_rows_per_sec,
        range_mode,
        range_matches: matches,
    })
}

/// Fit the PG position sweep coefficients.
///
/// The measured 52 -> 56 slope is noise-level and sometimes negative, so the
/// stored model clamps it to zero. The prefix-vs-scan gap is the signal.
pub fn fit_from_pg_sweep(path: &str) -> Result<CostModel, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let text = text.trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(text).map_err(|e| format!("{path}: {e}"))?;
    let f = |key: &str| num(&v, &["fit", key]);
    Ok(CostModel {
        point_prefix_us: f("pointPrefixUs")?,
        point_at_52_us: f("pointAt52Us")?,
        point_slope_us_per_bit: f("pointSlopeUsPerBit")?.max(0.0),
        range_prefix_ms: f("rangePrefixMs")?,
        range_at_52_ms: f("rangeAt52Ms")?,
        range_slope_ms_per_bit: f("rangeSlopeMsPerBit")?.max(0.0),
        ..CostModel::default()
    })
}

fn prefix_workload(rows: usize) -> Workload {
    Workload {
        fields: vec![
            spec("point", Role::Lookup, 4, 1000),
            spec("range", Role::Lookup, 256, 200),
        ],
        n_ids: rows.max(1) as u64,
        collision_tau: 0.01,
    }
}

fn prefix_trace() -> Trace {
    Trace {
        queries: vec![
            TraceQuery {
                field: "point".into(),
                kind: QueryKind::Point,
                count: 1000,
                selectivity: 0.001,
            },
            TraceQuery {
                field: "range".into(),
                kind: QueryKind::Range,
                count: 200,
                selectivity: 0.2,
            },
        ],
    }
}

fn pinned_workload(rows: usize) -> Workload {
    Workload {
        fields: vec![
            spec("timestamp", Role::Timestamp, 0, 0),
            spec("point", Role::Lookup, 4, 1000),
            spec("range", Role::Lookup, 256, 200),
        ],
        n_ids: rows.max(1) as u64,
        collision_tau: 0.01,
    }
}

fn pinned_trace() -> Trace {
    Trace {
        queries: vec![
            TraceQuery {
                field: "point".into(),
                kind: QueryKind::Point,
                count: 1000,
                selectivity: 0.001,
            },
            TraceQuery {
                field: "range".into(),
                kind: QueryKind::Range,
                count: 200,
                selectivity: 0.2,
            },
        ],
    }
}

fn bench_pair(
    name: &str,
    workload: &Workload,
    trace: &Trace,
    model: &CostModel,
    rows: usize,
    queries: usize,
) -> Result<Value, String> {
    let smith = plan_layout(&format!("{name}_smith"), workload)?;
    let calibrated = plan_layout_with_cost(&format!("{name}_cal"), workload, trace, model)?;
    let smith_pred = expected_cost(&smith.layout, trace, model);
    let cal_pred = calibrated
        .report
        .expected_cost_ms
        .ok_or_else(|| "calibrated plan has no cost".to_string())?;
    let smith_meas = bench_plan(&smith.layout, rows, queries)?;
    let cal_meas = bench_plan(&calibrated.layout, rows, queries)?;
    Ok(json!({
        "rows": rows,
        "queries": queries,
        "predicted": {
            "smithMs": smith_pred,
            "calibratedMs": cal_pred,
            "speedup": if cal_pred > 0.0 { smith_pred / cal_pred } else { 0.0 },
        },
        "smith": smith_meas.json(),
        "calibrated": cal_meas.json(),
        "measuredRangeSpeedup": if cal_meas.range_ms > 0.0 { smith_meas.range_ms / cal_meas.range_ms } else { 0.0 },
    }))
}

/// End-to-end SQLite benchmark of the Smith plan versus the calibrated plan.
///
/// Two workloads are measured:
/// - prefix: no timestamp, so the calibrated plan can put the range field at
///   bit 0 and range queries use a BLOB prefix index;
/// - pinned: timestamp first, so both plans full-scan for a range predicate
///   and the fitted position slope predicts only a small difference.
pub fn cost_model_bench(sqlite_path: &str, rows: usize, queries: usize) -> Result<String, String> {
    let model = fit_from_sqlite_composite(sqlite_path)?;
    let prefix = bench_pair(
        "prefix",
        &prefix_workload(rows),
        &prefix_trace(),
        &model,
        rows,
        queries,
    )?;
    let pinned = bench_pair(
        "pinned",
        &pinned_workload(rows),
        &pinned_trace(),
        &model,
        rows,
        queries,
    )?;
    let report = json!({
        "source": sqlite_path,
        "prefix": prefix,
        "pinned": pinned,
    });
    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
}
