//! genoid-bench CLI: CI/full/structured/browser/rejection/repair-grid/scaled runs.
use std::collections::HashSet;

use genoid::{
    allowed_ok, complete_layout, conformance_layout, dbkey_layout, gen_genoid, gen_hash_uuid,
    gen_math_random, gen_structured_single, gen_v4_native, gen_v7, generate_rust, plan_layout,
    read_field_u64, uuid_to_bytes, validate_id, Constraint, FieldSpec, FieldType, FillPlan,
    GenoPool, Interpreter, OsRng, Role, SeededRng, StructuredGenerator, V8Field, Workload,
};
use genoid_bench::{
    bench_repeated, collision_test, collision_test_sorted, compare_bench, e1_composition,
    e2_repair_vs_rejection, e3_collision_uniformity, e6_throughput,
};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("ci");
    match cmd {
        "ci" => run_ci(),
        "structured" => run_structured(),
        "e1" => run_e1(),
        "browser" => run_browser(),
        "full" => run_full(),
        "rejection" => run_rejection(),
        "repair-grid" => run_repair_grid(),
        "scaled" => run_scaled(),
        "showdown" => run_showdown(),
        "plan" => run_plan(),
        "codegen" => run_codegen(),
        other => {
            eprintln!(
                "usage: genoid-bench <ci|browser|full|structured|e1|rejection|repair-grid|scaled|showdown|plan|codegen> (got {other})"
            );
            std::process::exit(2);
        }
    }
}

fn run_structured() {
    println!("=== E1: composition correctness ===");
    let e1 = e1_composition(50_000);
    println!(
        "  fields checked: {} mismatches: {} violations: {} PASS={}",
        e1.fields_checked, e1.mismatches, e1.violations, e1.pass
    );
    println!("=== E2: repair vs rejection ===");
    for row in e2_repair_vs_rejection() {
        println!(
            "  k={} repairs/uuid={:.3} trials/uuid={}",
            row.k, row.repairs_per_uuid, row.trials_per_uuid
        );
    }
    println!("=== E3: collision ===");
    let e3 = e3_collision_uniformity(50_000);
    println!(
        "  n={} collisions={} bound50={:.2e} PASS={}",
        e3.n, e3.collisions, e3.bound50, e3.pass
    );
    println!("=== E6: throughput ===");
    let e6 = e6_throughput(50_000);
    println!(
        "  v4={:.0} base={:.0} structured={:.0}",
        e6.v4_ops, e6.base_ops, e6.struct_ops
    );
    if !e1.pass || !e3.pass {
        std::process::exit(1);
    }
}

fn run_e1() {
    let n: usize = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(500_000);
    let out = std::env::args()
        .nth(3)
        .unwrap_or_else(|| "results/e1-production-1500k.json".to_string());
    let started = std::time::Instant::now();
    let e1 = e1_composition(n);
    let layout = dbkey_layout();
    let ts_idx = layout
        .fields
        .iter()
        .position(|f| f.name == "timestamp")
        .unwrap();
    let ctr_idx = layout
        .fields
        .iter()
        .position(|f| f.name == "counter")
        .unwrap();
    let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(11, 12)).unwrap();
    let mut prev: Option<(u64, u64)> = None;
    let mut inversions = 0usize;
    let mono_n = 200_000usize;
    for _ in 0..mono_n {
        let id = gen.next_at(1_700_000_000_000);
        let b = uuid_to_bytes(&id).unwrap();
        let ts = read_field_u64(&b, &layout.fields[ts_idx]);
        let c = read_field_u64(&b, &layout.fields[ctr_idx]);
        if let Some((pts, pc)) = prev {
            if !(ts > pts || (ts == pts && c > pc)) {
                inversions += 1;
            }
        }
        prev = Some((ts, c));
    }
    let mut prod_checks = 0usize;
    let mut prod_violations = 0usize;
    for _ in 0..n {
        let b = uuid_to_bytes(&gen_structured_single(&layout)).unwrap();
        for f in &layout.fields {
            if let Some(c) = &f.constraint {
                if !c.monotonic {
                    prod_checks += 1;
                    if !allowed_ok(c, read_field_u64(&b, f)) {
                        prod_violations += 1;
                    }
                }
            }
        }
    }
    let mut seen = HashSet::with_capacity(n);
    let mut g = StructuredGenerator::new(layout.clone(), SeededRng::new(21, 22)).unwrap();
    for _ in 0..n {
        seen.insert(g.next_at(1_700_000_000_000));
    }
    let collisions = n - seen.len();
    let pass = e1.pass && inversions == 0 && collisions == 0 && prod_violations == 0;
    let doc = serde_json::json!({
        "experiment": "E1-production",
        "description": "Composition correctness and monotonicity on the shipped Rust path",
        "algorithm": "direct-v8",
        "layout": "dbkey",
        "sample_count": n,
        "structured_field_count": 3,
        "total_field_checks": e1.fields_checked,
        "mismatches": e1.mismatches,
        "constraint_violations": e1.violations,
        "monotonic_sample_count": mono_n,
        "monotonicity_violations": inversions,
        "production_constraint_checks": prod_checks,
        "production_constraint_violations": prod_violations,
        "collision_test_n": n,
        "collision_count": collisions,
        "pass": pass,
        "elapsed_ms": started.elapsed().as_secs_f64() * 1000.0,
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(out, serde_json::to_string_pretty(&doc).unwrap() + "\n").unwrap();
    println!(
        "E1: fields={} mismatches={} violations={} inversions={} prod_violations={} collisions={} PASS={}",
        e1.fields_checked, e1.mismatches, e1.violations, inversions, prod_violations, collisions, pass
    );
    if !pass {
        std::process::exit(1);
    }
}

fn run_ci() {
    println!("=== GenoID CI benchmark (Rust) ===");
    let n_sync = 50_000;
    let trials = 5;
    let v4 = bench_repeated(gen_v4_native, n_sync, trials);
    let base = bench_repeated(gen_genoid, n_sync, trials);
    let mut pool = GenoPool::new(64);
    let pooled = bench_repeated(|| pool.next_id(), n_sync, trials);
    let layout = dbkey_layout();
    let structured = bench_repeated(|| gen_structured_single(&layout), 10_000, trials);
    for (name, s) in [
        ("v4-native", &v4),
        ("genoid-v8", &base),
        ("legacy-pool", &pooled),
        ("genoid-structured", &structured),
    ] {
        println!("{}", genoid_bench::format_stat(name, s));
    }
    let cmp = compare_bench(&base, &v4);
    println!(
        "  base-vs-v4: t={:.3} df={:.1} p={:.3} d={:.3}",
        cmp.t, cmp.df, cmp.p, cmp.d
    );
    let n_coll = 20_000;
    let c1 = collision_test(gen_genoid, n_coll);
    let mut pool2 = GenoPool::new(64);
    let c3 = collision_test_sorted(|| pool2.next_id(), n_coll);
    println!(
        "  collisions genoid-v8 n={} -> {} PASS={}",
        n_coll,
        c1,
        c1 == 0
    );
    println!(
        "  collisions legacy-pool n={} -> {} PASS={}",
        n_coll,
        c3,
        c3 == 0
    );
    let c2 = collision_test(|| gen_structured_single(&layout), 20_000);
    println!("  collisions structured n=20000 -> {} PASS={}", c2, c2 == 0);
    if c1 != 0 || c2 != 0 || c3 != 0 {
        std::process::exit(1);
    }
}

fn run_browser() {
    println!("=== GenoID browser benchmark (Rust headless) ===");
    let trials = 5;
    let n_sync = 50_000;
    let layout = dbkey_layout();
    let mut pool = GenoPool::new(64);
    let v4 = genoid_bench::bench_repeated(gen_v4_native, n_sync, trials);
    let v7 = genoid_bench::bench_repeated(gen_v7, n_sync, trials);
    let hash = genoid_bench::bench_repeated(gen_hash_uuid, 5_000, 3);
    let mr = genoid_bench::bench_repeated(gen_math_random, n_sync, trials);
    let base = genoid_bench::bench_repeated(gen_genoid, n_sync, trials);
    let pooled = genoid_bench::bench_repeated(|| pool.next_id(), n_sync, trials);
    let structured =
        genoid_bench::bench_repeated(|| gen_structured_single(&layout), 10_000, trials);
    let rows = [
        ("v4", v4),
        ("v7", v7),
        ("hash", hash),
        ("mr", mr),
        ("geno", base),
        ("legacy-pool", pooled),
        ("geno-struct", structured),
    ];
    for (name, s) in &rows {
        println!("{}", genoid_bench::format_stat(name, s));
    }
    let n_coll = 20_000;
    let mut p2 = GenoPool::new(64);
    let cases: Vec<(&str, usize)> = vec![
        ("v4", genoid_bench::collision_test(gen_v4_native, n_coll)),
        ("v7", genoid_bench::collision_test(gen_v7, n_coll)),
        ("hash", genoid_bench::collision_test(gen_hash_uuid, 2_000)),
        ("mr", genoid_bench::collision_test(gen_math_random, n_coll)),
        ("geno", genoid_bench::collision_test(gen_genoid, n_coll)),
        (
            "legacy-pool",
            genoid_bench::collision_test_sorted(|| p2.next_id(), n_coll),
        ),
        (
            "geno-struct",
            genoid_bench::collision_test(|| gen_structured_single(&layout), n_coll),
        ),
    ];
    for (name, c) in cases {
        println!("  coll {:12} n={} -> {} PASS={}", name, n_coll, c, c == 0);
        if c != 0 {
            std::process::exit(1);
        }
    }
}

fn run_full() {
    for (u, v) in [
        (genoid::gen_v4_native(), '4'),
        (genoid::gen_v7(), '7'),
        (genoid::gen_math_random(), '4'),
    ] {
        assert!(genoid_bench::validate_format(&u, v));
    }
    assert!(genoid_bench::validate_format(&genoid::gen_hash_uuid(), '5'));
    let mut pool = genoid::GenoPool::new(64);
    assert!(genoid_bench::validate_format(&pool.next_id(), '8'));
    println!("format validation: v4, v7, math.random, hash, geno OK");
    run_browser();
    let ids: Vec<String> = (0..2000).map(|_| genoid::gen_v4_native()).collect();
    let u = genoid_bench::uniformity_test(&ids);
    println!(
        "uniformity v4: balance={:.5} chi2={:.2} pass={}",
        u.bit_balance, u.chi_sq, u.pass
    );
    if !u.pass {
        std::process::exit(1);
    }
}

fn run_rejection() {
    let cells = genoid_bench::rejection_sweep(10_000);
    let rows: Vec<genoid_bench::RejectionRow> = cells.iter().map(Into::into).collect();
    let bad = cells
        .iter()
        .filter(|c| !c.geno_repairs_per_id.is_finite() || !c.rejection_trials_per_id.is_finite())
        .count();
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        "results/rejection-sweep.json",
        serde_json::to_string_pretty(&rows).unwrap() + "\n",
    )
    .unwrap();
    println!(
        "wrote results/rejection-sweep.json ({} cells, {} bad)",
        cells.len(),
        bad
    );
    if bad > 0 {
        std::process::exit(1);
    }
}

fn run_repair_grid() {
    let cells = genoid_bench::repair_grid(200_000, 0x9E3779B9);
    let failed = cells.iter().filter(|c| !c.pass).count();
    for c in &cells {
        println!(
            "  m={} l={}: maxDev {:.4}pp {}",
            c.m,
            c.ell,
            c.max_dev_pp,
            if c.pass { "PASS" } else { "FAIL" }
        );
    }
    let (pmin, pmax, pinned) = genoid_bench::range_clamp_mass(8, 10, 245);
    println!(
        "  range(8,10,245): pMin={:.4} pMax={:.4} pinned={:.4}",
        pmin, pmax, pinned
    );
    if failed > 0 {
        eprintln!("{} grid cells failed", failed);
        std::process::exit(1);
    }
}

fn run_scaled() {
    let n: usize = std::env::var("GENOID_N")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200_000);
    let mut pool = genoid::GenoPool::new(64);
    let r = genoid_bench::collision_test_scaled(|| pool.next_id(), n);
    println!(
        "scaled: n={} collisions={} {:.0} ops/s table={:.1}MiB",
        r.n, r.collisions, r.ops_per_sec, r.table_mb
    );
    if r.collisions != 0 {
        std::process::exit(1);
    }
}
const SHOWDOWN_CSS: &str = r#"
:root { color-scheme: dark; }
body { font-family: ui-sans-serif, system-ui, -apple-system, Segoe UI, sans-serif;
       background: #0b1020; color: #e8ecf5; margin: 0; padding: 32px; }
h1 { font-size: 28px; margin: 0 0 4px; letter-spacing: -0.02em; }
h2 { font-size: 18px; margin: 32px 0 12px; color: #a9b4cc; text-transform: uppercase; letter-spacing: .08em; }
.sub { color: #7f8aa3; margin-bottom: 24px; }
.grid { display: grid; grid-template-columns: 1fr; gap: 10px; max-width: 980px; }
.row { display: grid; grid-template-columns: 180px 1fr 140px; align-items: center; gap: 14px; }
.label { color: #c6cee0; font-size: 14px; }
.track { height: 22px; background: #161d33; border-radius: 6px; overflow: hidden; }
.bar { height: 100%; background: linear-gradient(90deg, #3d7eff, #6ee7ff); border-radius: 6px; }
.val { text-align: right; font-variant-numeric: tabular-nums; color: #9fb0d0; font-size: 14px; }
table { border-collapse: collapse; max-width: 980px; width: 100%; font-size: 14px; }
th, td { text-align: left; padding: 9px 12px; border-bottom: 1px solid #1d2740; }
th { color: #8f9bb5; font-weight: 600; }
.pass { color: #4ade80; font-weight: 700; }
.fail { color: #f87171; font-weight: 700; }
.badge { display: inline-block; padding: 2px 8px; border-radius: 999px; background: #16213c; color: #8ea4cc; font-size: 12px; }
.note { color: #7f8aa3; font-size: 13px; margin-top: 8px; }
code { background: #141b2e; padding: 1px 5px; border-radius: 4px; }
"#;

fn showdown_chi(counts: &[u32], expected: f64) -> f64 {
    counts
        .iter()
        .map(|&c| {
            let d = c as f64 - expected;
            d * d / expected
        })
        .sum()
}

fn showdown_bar(name: &str, ops: f64, max: f64) -> String {
    let pct = if max > 0.0 { ops / max * 100.0 } else { 0.0 };
    format!(
        "<div class=\"row\"><span class=\"label\">{}</span><div class=\"track\"><div class=\"bar\" style=\"width:{:.1}%\"></div></div><span class=\"val\">{:.0} ops/s</span></div>",
        name, pct, ops
    )
}

fn showdown_check(name: &str, observed: &str, pass: bool) -> String {
    format!(
        "<tr><td>{}</td><td>{}</td><td class=\"{}\">{}</td></tr>",
        name,
        observed,
        if pass { "pass" } else { "fail" },
        if pass { "PASS" } else { "FAIL" }
    )
}

fn run_showdown() {
    let trials = 5usize;
    let n = 50_000usize;
    let layout = dbkey_layout();

    let v4 = genoid_bench::bench_repeated(gen_v4_native, n, trials);
    let direct = genoid_bench::bench_repeated(gen_genoid, n, trials);
    let mut buffered = genoid::BufferedV8::new(256);
    let buffered_stat = genoid_bench::bench_repeated(|| buffered.next_id(), n, trials);
    let mut pool = GenoPool::new(256);
    let pooled = genoid_bench::bench_repeated(|| pool.next_id(), n, trials);
    let single = genoid_bench::bench_repeated(|| gen_structured_single(&layout), n / 2, trials);
    let mut stream = StructuredGenerator::new(layout.clone(), OsRng).unwrap();
    let streaming = genoid_bench::bench_repeated(|| stream.next_id(), n, trials);
    let arms = [
        ("platform v4", &v4),
        ("genoid v8 (direct)", &direct),
        ("buffered v8 (no GA)", &buffered_stat),
        ("legacy GA pool", &pooled),
        ("structured single", &single),
        ("structured stream", &streaming),
    ];
    let max_ops = arms.iter().map(|(_, s)| s.mean).fold(0.0, f64::max);

    let allowed = complete_layout(
        "uniform5",
        vec![V8Field {
            name: "s".into(),
            start: 0,
            length: 8,
            ftype: FieldType::Shard,
            constraint: Some(genoid::Constraint {
                allowed: Some(vec![1, 2, 3, 4, 5]),
                ..Default::default()
            }),
            value: None,
        }],
    );
    let draws = 200_000u32;
    let mut g = StructuredGenerator::new(allowed.clone(), SeededRng::new(3, 4)).unwrap();
    let mut counts = [0u32; 5];
    for _ in 0..draws {
        let id = g.next_at(1_700_000_000_000);
        let b = uuid_to_bytes(&id).unwrap();
        let v = read_field_u64(&b, allowed.fields.iter().find(|f| f.name == "s").unwrap());
        counts[(v - 1) as usize] += 1;
    }
    let chi_allowed = showdown_chi(&counts, draws as f64 / 5.0);

    let conf = conformance_layout();
    let mut g = StructuredGenerator::new(conf.clone(), SeededRng::new(5, 6)).unwrap();
    let mut buckets = [0u32; 10];
    for _ in 0..draws {
        let id = g.next_at(1_700_000_000_000);
        let b = uuid_to_bytes(&id).unwrap();
        let v = read_field_u64(&b, conf.fields.iter().find(|f| f.name == "window").unwrap());
        let bucket = ((v - 100) * 10 / 4900).min(9) as usize;
        buckets[bucket] += 1;
    }
    let chi_range = showdown_chi(&buckets, draws as f64 / 10.0);

    let mut g = StructuredGenerator::new(dbkey_layout(), SeededRng::new(11, 12)).unwrap();
    let tick = 1_700_000_000_000u64;
    let mut prev: Option<(u64, u64)> = None;
    let mut inversions = 0usize;
    let mut ticks = HashSet::new();
    let mut resets = 0usize;
    let mut last_ts = 0u64;
    for _ in 0..200_000 {
        let id = g.next_at(tick);
        let b = uuid_to_bytes(&id).unwrap();
        let ts = read_field_u64(
            &b,
            layout
                .fields
                .iter()
                .find(|f| f.name == "timestamp")
                .unwrap(),
        );
        let c = read_field_u64(
            &b,
            layout.fields.iter().find(|f| f.name == "counter").unwrap(),
        );
        ticks.insert(ts);
        if let Some((pts, pc)) = prev {
            if !(ts > pts || (ts == pts && c > pc)) {
                inversions += 1;
            }
            if ts > pts && c == 0 {
                resets += 1;
            }
        }
        prev = Some((ts, c));
        last_ts = ts;
    }
    let regress_id = g.next_at(1_000);
    let regress_ts = read_field_u64(
        &uuid_to_bytes(&regress_id).unwrap(),
        layout
            .fields
            .iter()
            .find(|f| f.name == "timestamp")
            .unwrap(),
    );
    let clock_ok = regress_ts >= last_ts;
    let tick_bumps = ticks.len().saturating_sub(1);

    let mut violations = 0usize;
    for l in [
        dbkey_layout(),
        genoid::multitenant_layout(),
        genoid::eventsourcing_layout(),
        conformance_layout(),
    ] {
        let mut gen = StructuredGenerator::new(l.clone(), SeededRng::new(17, 18)).unwrap();
        for _ in 0..20_000 {
            let id = gen.next_at(1_700_000_000_000);
            let b = uuid_to_bytes(&id).unwrap();
            for f in &l.fields {
                if let Some(c) = &f.constraint {
                    if !c.monotonic && !allowed_ok(c, read_field_u64(&b, f)) {
                        violations += 1;
                    }
                }
            }
        }
    }

    let mut seen = HashSet::with_capacity(200_000);
    let mut g = StructuredGenerator::new(layout.clone(), SeededRng::new(21, 22)).unwrap();
    for _ in 0..200_000 {
        seen.insert(g.next_at(1_700_000_000_000));
    }
    let collisions = 200_000 - seen.len();

    println!("=== GenoID Showdown ===");
    for (name, s) in arms {
        println!("{}", genoid_bench::format_stat(name, s));
    }
    println!("  uniformity allowed chi2={chi_allowed:.3} (df=4)");
    println!("  uniformity range   chi2={chi_range:.3} (df=9)");
    println!("  monotonic inversions={inversions} tick_bumps={tick_bumps} resets={resets}");
    println!("  clock regression after {last_ts} -> {regress_ts}: pass={clock_ok}");
    println!("  constraint violations={violations} collisions={collisions}");

    let checks = [
        (
            "Allowed-set uniformity",
            format!("chi2={chi_allowed:.3}, df=4"),
            chi_allowed < 20.0,
        ),
        (
            "Range uniformity",
            format!("chi2={chi_range:.3}, df=9"),
            chi_range < 30.0,
        ),
        (
            "Monotonic counter",
            format!("{inversions} inversions, {tick_bumps} tick bumps"),
            inversions == 0 && tick_bumps > 0,
        ),
        (
            "Counter resets on tick",
            format!("{resets} resets"),
            resets > 0,
        ),
        (
            "Clamped clock",
            format!("{last_ts} -> {regress_ts}"),
            clock_ok,
        ),
        (
            "Constraint violations",
            format!("{violations}"),
            violations == 0,
        ),
        (
            "Collisions (200k)",
            format!("{collisions}"),
            collisions == 0,
        ),
    ];

    let json = genoid_bench::ShowdownDoc {
        throughput: arms
            .iter()
            .map(|(name, s)| genoid_bench::ShowdownArm {
                name: (*name).to_string(),
                ops_per_sec: s.mean,
                ci95: (s.ci95.0, s.ci95.1),
                trials: s.trials,
            })
            .collect(),
        uniformity: genoid_bench::ShowdownUniformity {
            allowed_chi2_df4: chi_allowed,
            range_chi2_df9: chi_range,
            draws,
        },
        monotonic: genoid_bench::ShowdownMonotonic {
            inversions,
            tick_bumps,
            resets,
            clock_regression_pass: clock_ok,
        },
        violations,
        collisions,
        checks: checks
            .iter()
            .map(|(name, observed, pass)| genoid_bench::ShowdownCheck {
                name: (*name).to_string(),
                observed: observed.clone(),
                pass: *pass,
            })
            .collect(),
    };
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        "results/showdown.json",
        serde_json::to_string_pretty(&json).unwrap() + "\n",
    )
    .unwrap();

    let mut html = String::new();
    html.push_str("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>GenoID Showdown</title><style>");
    html.push_str(SHOWDOWN_CSS);
    html.push_str("</style></head><body>");
    html.push_str("<h1>GenoID Showdown</h1>");
    html.push_str("<div class=\"sub\">Same-rig microbenchmarks and conformance checks. Ratios only; no cross-host claim.</div>");
    html.push_str("<h2>Throughput</h2><div class=\"grid\">");
    for (name, s) in arms {
        html.push_str(&showdown_bar(name, s.mean, max_ops));
    }
    html.push_str("</div>");
    html.push_str(
        "<h2>Conformance checks</h2><table><tr><th>Check</th><th>Observed</th><th>Result</th></tr>",
    );
    for (name, observed, pass) in &checks {
        html.push_str(&showdown_check(name, observed, *pass));
    }
    html.push_str("</table>");
    html.push_str(
        "<h2>What changed</h2><table><tr><th>Defect</th><th>Before</th><th>After</th></tr>",
    );
    for (defect, before, after) in [
        (
            "Allowed-set draw",
            "index modulo (biased)",
            "Lemire exact bounded draw",
        ),
        (
            "Range draw",
            "clamp (endpoint mass)",
            "uniform draw over [min,max]",
        ),
        (
            "Counter",
            "wrap at 2^l (order inversion)",
            "stall to next tick, reset to 0",
        ),
        ("Clock", "raw now (regresses)", "max(now, last)"),
        (
            "Fixed field",
            "skipped when unconstrained",
            "always written",
        ),
        ("v8 default", "34-byte GA pool", "16-byte direct CSPRNG"),
        (
            "Layout validation",
            "permissive",
            "out-of-width/ambiguous rejected",
        ),
    ] {
        html.push_str(&format!(
            "<tr><td>{}</td><td><code>{}</code></td><td>{}</td></tr>",
            defect, before, after
        ));
    }
    html.push_str("</table>");
    html.push_str("<div class=\"note\">Reproduce: <code>cargo run -q -p genoid-bench -- showdown</code> and <code>cargo test -p genoid --test conformance</code>.</div>");
    html.push_str("</body></html>");
    std::fs::write("results/showdown.html", html).unwrap();
    println!("wrote results/showdown.json and results/showdown.html");

    if checks.iter().any(|(_, _, pass)| !pass) {
        std::process::exit(1);
    }
}

fn run_plan() {
    let workload = Workload {
        fields: vec![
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
                weight: 7987,
            },
            FieldSpec {
                name: "region".into(),
                role: Role::Lookup,
                cardinality: 4,
                width: None,
                weight: 1530,
            },
            FieldSpec {
                name: "counter".into(),
                role: Role::Counter,
                cardinality: 0,
                width: None,
                weight: 0,
            },
        ],
        n_ids: 200_000,
        collision_tau: 0.01,
    };
    let planned = plan_layout("tenant_heavy", &workload).unwrap();
    println!("=== GenoID planner ===");
    println!("  order:   {:?}", planned.report.order);
    println!("  widths:  {:?}", planned.report.widths);
    println!(
        "  residual {} bits (needs {})",
        planned.report.residual_bits, planned.report.required_residual
    );
    for f in &planned.layout.fields {
        if !f.name.starts_with("rand_") {
            println!(
                "  {} @ {}..{} {:?}",
                f.name,
                f.start,
                f.start + f.length,
                f.ftype
            );
        }
    }
    let plan = FillPlan::compile(&planned.layout).unwrap();
    println!("  plan fingerprint: {:02x?}", plan.fingerprint());
    let mut interp = Interpreter::new(plan, SeededRng::new(1, 2));
    for _ in 0..5 {
        let id = interp.next_id_at(1_700_000_000_000);
        println!("  {id}  valid={}", validate_id(&id, &planned.layout));
        if !validate_id(&id, &planned.layout) {
            std::process::exit(1);
        }
    }
}

fn run_codegen() {
    let layout = complete_layout(
        "packed",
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
                name: "a".into(),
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
                name: "b".into(),
                start: 66,
                length: 8,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    min: Some(10),
                    max: Some(245),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "c".into(),
                start: 74,
                length: 4,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![7, 9]),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    );
    let plan = FillPlan::compile(&layout).unwrap();
    print!("{}", generate_rust(&plan));
}
