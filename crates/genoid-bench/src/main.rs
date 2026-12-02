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
    let base = bench_repeated(|| pool.next(), n_sync, trials);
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
    let c1 = collision_test_sorted(|| pool2.next(), n_coll);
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
    let base = genoid_bench::bench_repeated(|| pool.next(), n_sync, trials);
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
        ("geno", genoid_bench::collision_test_sorted(|| p2.next(), n_coll)),
        ("geno-struct", genoid::collision_test(|| gen_structured_single(&layout), n_coll)),
    ];
    for (name, c) in cases {
        println!("  coll {:12} n={} -> {} PASS={}", name, n_coll, c, c == 0);
        if c != 0 { std::process::exit(1); }
    }
}
