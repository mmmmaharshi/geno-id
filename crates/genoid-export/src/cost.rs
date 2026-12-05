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
