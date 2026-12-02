//! genoid-bench CLI: Rust port of bun run bench-ci + bench-structured (E1-E6).
use genoid::{collision_test, dbkey_layout, gen_hash_uuid, gen_math_random, gen_structured_single, gen_v4_native, gen_v7, GenoPool};
use genoid_bench::{
    bench_repeated, collision_test_sorted, compare_bench, e1_composition,
    e2_repair_vs_rejection, e3_collision_uniformity, e6_throughput,
};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("ci");
    match cmd {
        "structured" => run_structured(),
        "browser" => run_browser(),
        "full" => run_full(),
        "rejection" => run_rejection(),
        "repair-grid" => run_repair_grid(),
        "scaled" => run_scaled(),
        _ => run_ci(),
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

fn run_ci() {
    println!("=== GenoID CI benchmark (Rust) ===");
    let n_sync = 50_000;
    let trials = 5;
    let v4 = bench_repeated(gen_v4_native, n_sync, trials);
    let mut pool = GenoPool::new(64);
    let base = bench_repeated(|| pool.next_id(), n_sync, trials);
    let layout = dbkey_layout();
    let structured = bench_repeated(|| gen_structured_single(&layout), 10_000, trials);
    for (name, s) in [
        ("v4-native", &v4),
        ("genoid-v8", &base),
        ("genoid-structured", &structured),
    ] {
        println!(
            "  {:16} {:>10.0} ops/s CI[{:.0}-{:.0}]",
            name, s.mean, s.ci95.0, s.ci95.1
        );
    }
    let cmp = compare_bench(&base, &v4);
    println!(
        "  base-vs-v4: t={:.3} df={:.1} p={:.3} d={:.3}",
        cmp.t, cmp.df, cmp.p, cmp.d
    );
    let n_coll = 20_000;
    let mut pool2 = GenoPool::new(64);
    let c1 = collision_test_sorted(|| pool2.next_id(), n_coll);
    println!(
        "  collisions genoid-v8 n={} -> {} PASS={}",
        n_coll,
        c1,
        c1 == 0
    );
    let c2 = collision_test(|| gen_structured_single(&layout), 20_000);
    println!("  collisions structured n=20000 -> {} PASS={}", c2, c2 == 0);
    if c1 != 0 || c2 != 0 {
        std::process::exit(1);
    }
}

fn run_browser() {
    // Rust port of src/benchmark.ts browser table: same 6 algos, speed + collisions.
    println!("=== GenoID browser benchmark (Rust headless) ===");
    let trials = 5;
    let n_sync = 50_000;
    let layout = dbkey_layout();
    let mut pool = GenoPool::new(64);
    let algos: Vec<(&str, f64, u64)> = vec![
        ("v4", 122.0, 0),
        ("v7", 74.0, 0),
        ("hash", 121.0, 0),
        ("mr", 122.0, 0),
        ("geno", 122.0, 0),
        ("geno-struct", 50.0, 0),
    ];
    let _ = algos;
    let v4 = genoid_bench::bench_repeated(gen_v4_native, n_sync, trials);
    let v7 = genoid_bench::bench_repeated(gen_v7, n_sync, trials);
    let hash = genoid_bench::bench_repeated(gen_hash_uuid, 5_000, 3);
    let mr = genoid_bench::bench_repeated(gen_math_random, n_sync, trials);
    let base = genoid_bench::bench_repeated(|| pool.next_id(), n_sync, trials);
    let structured = genoid_bench::bench_repeated(|| gen_structured_single(&layout), 10_000, trials);
    let rows = [("v4", v4), ("v7", v7), ("hash", hash), ("mr", mr), ("geno", base), ("geno-struct", structured)];
    for (name, s) in &rows {
        println!("  {:12} {:>10.0} ops/s mean±{:.0} CI[{:.0}-{:.0}]", name, s.mean, s.std, s.ci95.0, s.ci95.1);
    }
    let n_coll = 20_000;
    let mut p2 = GenoPool::new(64);
    let cases: Vec<(&str, usize)> = vec![
        ("v4", genoid::collision_test(gen_v4_native, n_coll)),
        ("v7", genoid::collision_test(gen_v7, n_coll)),
        ("hash", genoid::collision_test(gen_hash_uuid, 2_000)),
        ("mr", genoid::collision_test(gen_math_random, n_coll)),
        ("geno", genoid_bench::collision_test_sorted(|| p2.next_id(), n_coll)),
        ("geno-struct", genoid::collision_test(|| gen_structured_single(&layout), n_coll)),
    ];
    for (name, c) in cases {
        println!("  coll {:12} n={} -> {} PASS={}", name, n_coll, c, c == 0);
        if c != 0 { std::process::exit(1); }
    }
}

fn run_full() {
    // Rust port of bun run bench.ts: format validation + speed + collision + uniformity.
    for (u, v) in [(genoid::gen_v4_native(), '4'), (genoid::gen_v7(), '7'), (genoid::gen_math_random(), '4')] {
        assert!(genoid_bench::validate_format(&u, v));
    }
    assert!(genoid_bench::validate_format(&genoid::gen_hash_uuid(), '5'));
    let mut pool = genoid::GenoPool::new(64);
    assert!(genoid_bench::validate_format(&pool.next_id(), '8'));
    println!("format validation: v4, v7, math.random, hash, geno OK");
    run_browser();
    let ids: Vec<String> = (0..2000).map(|_| genoid::gen_v4_native()).collect();
    let u = genoid_bench::uniformity_test(&ids);
    println!("uniformity v4: balance={:.5} chi2={:.2} pass={}", u.bit_balance, u.chi_sq, u.pass);
    if !u.pass { std::process::exit(1); }
}

fn run_rejection() {
    // Rust port of bun run bench-rejection: O(k) repair vs O((1/d)^k) rejection.
    let cells = genoid_bench::rejection_sweep(10_000);
    let rows: Vec<serde_json_like::Json> = cells.iter().map(|c| serde_json_like::Json::Obj(vec![
        ("k".into(), serde_json_like::Json::Num(c.k as f64)),
        ("allowedSize".into(), serde_json_like::Json::Num(c.allowed_size as f64)),
        ("density".into(), serde_json_like::Json::Num(c.density)),
        ("genoRepairsPerId".into(), serde_json_like::Json::Num(c.geno_repairs_per_id)),
        ("genoNsPerId".into(), serde_json_like::Json::Num(c.geno_ns_per_id)),
        ("rejectionTrialsPerId".into(), serde_json_like::Json::Num(c.rejection_trials_per_id)),
        ("rejectionTrialsMeasured".into(), serde_json_like::Json::Bool(c.rejection_measured)),
        ("speedupVsGeno".into(), serde_json_like::Json::Num(c.speedup)),
    ])).collect();
    let bad = cells.iter().filter(|c| !c.geno_repairs_per_id.is_finite() || !c.rejection_trials_per_id.is_finite()).count();
    std::fs::create_dir_all("results").ok();
    let mut out = String::from("[\n");
    for (i, r) in rows.iter().enumerate() {
        out.push_str(&format!("  {}{}\n", json_str(r), if i + 1 < rows.len() { "," } else { "" }));
    }
    out.push_str("]\n");
    std::fs::write("results/rejection-sweep.json", out).unwrap();
    println!("wrote results/rejection-sweep.json ({} cells, {} bad)", cells.len(), bad);
    if bad > 0 { std::process::exit(1); }
}

fn json_str(j: &serde_json_like::Json) -> String {
    match j {
        serde_json_like::Json::Num(n) => format!("{}", n),
        serde_json_like::Json::Bool(b) => format!("{}", b),
        serde_json_like::Json::Str(s) => format!("\"{}\"", s),
        serde_json_like::Json::Obj(kv) => {
            let inner: Vec<String> = kv.iter().map(|(k, v)| format!("\"{}\": {}", k, json_str(v))).collect();
            format!("{{{}}}", inner.join(", "))
        }
        _ => "null".into(),
    }
}

mod serde_json_like {
    #[allow(dead_code)]
    pub enum Json { Num(f64), Bool(bool), Str(String), Obj(Vec<(String, Json)>), Null }
}

fn run_repair_grid() {
    // Rust port of bench-repair-grid.ts: measured vs closed-form deviation < 0.5pp.
    let cells = genoid_bench::repair_grid(200_000, 0x9E3779B9);
    let failed = cells.iter().filter(|c| !c.pass).count();
    for c in &cells {
        println!("  m={} l={}: maxDev {:.4}pp {}", c.m, c.ell, c.max_dev_pp, if c.pass { "PASS" } else { "FAIL" });
    }
    let (pmin, pmax, pinned) = genoid_bench::range_clamp_mass(8, 10, 245);
    println!("  range(8,10,245): pMin={:.4} pMax={:.4} pinned={:.4}", pmin, pmax, pinned);
    if failed > 0 {
        eprintln!("{} grid cells failed", failed);
        std::process::exit(1);
    }
}

fn run_scaled() {
    // Rust port of the weekly 100M collision gate at smoke scale (override via GENOID_N).
    let n: usize = std::env::var("GENOID_N").ok().and_then(|s| s.parse().ok()).unwrap_or(200_000);
    let mut pool = genoid::GenoPool::new(64);
    let r = genoid_bench::collision_test_scaled(|| pool.next_id(), n);
    println!("scaled: n={} collisions={} {:.0} ops/s table={:.1}MiB", r.n, r.collisions, r.ops_per_sec, r.table_mb);
    if r.collisions != 0 { std::process::exit(1); }
}
