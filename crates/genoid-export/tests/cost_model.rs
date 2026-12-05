//! Cost-model fit and before/after report tests.

use std::path::{Path, PathBuf};

use genoid_export::cost::{
    cost_model_bench, cost_model_report, fit_from_pg_sweep, fit_from_sqlite_composite,
};
use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sqlite_path() -> String {
    root()
        .join("results/db-sqlite-composite.json")
        .to_string_lossy()
        .into_owned()
}

fn pg_path() -> String {
    root()
        .join("results/db-native.json")
        .to_string_lossy()
        .into_owned()
}

fn pg_fit_path() -> String {
    root()
        .join("results/cost-model-pg.json")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn fit_matches_archived_sqlite_points() {
    let m = fit_from_sqlite_composite(&sqlite_path()).unwrap();
    assert!(
        (m.point_at_52_us - 11.71).abs() < 0.1,
        "{}",
        m.point_at_52_us
    );
    assert!(
        (m.point_slope_us_per_bit - 0.62).abs() < 0.05,
        "{}",
        m.point_slope_us_per_bit
    );
    assert!(
        (m.range_at_52_ms - 22.72).abs() < 0.1,
        "{}",
        m.range_at_52_ms
    );
    assert!(
        (m.range_slope_ms_per_bit - 1.8075).abs() < 0.05,
        "{}",
        m.range_slope_ms_per_bit
    );
    assert!(
        (m.range_prefix_ms - 7.38).abs() < 0.1,
        "{}",
        m.range_prefix_ms
    );
}

#[test]
fn report_contains_measured_sources_and_model() {
    let report = cost_model_report(&sqlite_path(), &pg_path()).unwrap();
    let v: Value = serde_json::from_str(&report).unwrap();
    assert!(v["measured"]["sqlite_composite"]["embeddedRangeMs"]
        .as_f64()
        .is_some());
    assert!(v["measured"]["postgres"]["structuredPointP50"]
        .as_f64()
        .is_some());
    assert!(v["model"]["rangeAt52Ms"].as_f64().is_some());
}

#[test]
fn calibrated_mixed_plan_beats_smith() {
    let report = cost_model_report(&sqlite_path(), &pg_path()).unwrap();
    let v: Value = serde_json::from_str(&report).unwrap();
    let mixed = v["beforeAfter"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["trace"] == "mixed_point_range")
        .unwrap();
    let smith = mixed["smith"]["expectedCostMs"].as_f64().unwrap();
    let calibrated = mixed["calibrated"]["expectedCostMs"].as_f64().unwrap();
    assert!(calibrated < smith, "smith {smith} calibrated {calibrated}");
    assert_eq!(mixed["calibrated"]["order"][0], "timestamp");
}

#[test]
fn sqlite_bench_shows_a_measured_range_win() {
    let report = cost_model_bench(&sqlite_path(), 2_000, 40).unwrap();
    let v: Value = serde_json::from_str(&report).unwrap();
    let prefix = &v["prefix"];
    let smith = prefix["smith"]["rangeMs"].as_f64().unwrap();
    let calibrated = prefix["calibrated"]["rangeMs"].as_f64().unwrap();
    assert!(
        calibrated < smith,
        "calibrated {calibrated} ms vs smith {smith} ms"
    );
    assert!(prefix["predicted"]["speedup"].as_f64().unwrap() > 1.5);
    assert_eq!(prefix["smith"]["rangeMode"], "full-scan");
    assert_eq!(prefix["calibrated"]["rangeMode"], "prefix-index");
}

#[test]
fn pinned_bench_is_measured_and_near_parity() {
    let report = cost_model_bench(&sqlite_path(), 2_000, 40).unwrap();
    let v: Value = serde_json::from_str(&report).unwrap();
    let pinned = &v["pinned"];
    let smith = pinned["smith"]["rangeMs"].as_f64().unwrap();
    let calibrated = pinned["calibrated"]["rangeMs"].as_f64().unwrap();
    let ratio = smith / calibrated;
    assert!((0.5..2.0).contains(&ratio), "ratio {ratio}");
    let sp = pinned["smith"]["pointUs"].as_f64().unwrap();
    let cp = pinned["calibrated"]["pointUs"].as_f64().unwrap();
    assert!(
        (sp / cp).clamp(0.5, 2.0) == sp / cp,
        "point parity {sp}/{cp}"
    );
}

#[test]
fn pg_fit_uses_archived_position_coefficients() {
    let m = fit_from_pg_sweep(&pg_fit_path()).unwrap();
    assert!(
        (m.range_prefix_ms - 7.81).abs() < 2.0,
        "{}",
        m.range_prefix_ms
    );
    assert!(
        (m.range_at_52_ms - 590.0).abs() < 80.0,
        "{}",
        m.range_at_52_ms
    );
    assert!(
        m.range_slope_ms_per_bit >= 0.0 && m.range_slope_ms_per_bit < 5.0,
        "{}",
        m.range_slope_ms_per_bit
    );
    assert!(m.point_prefix_us > 0.0);
}
