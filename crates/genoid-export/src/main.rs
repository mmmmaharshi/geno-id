//! genoid-export CLI: Rust port of bench-db.ts (SQLite locality matrix).
use std::time::Instant;

fn arg(name: &str, def: &str) -> String {
    std::env::args()
        .find(|a| a.starts_with(&format!("--{}=", name)))
        .map(|a| a[name.len() + 3..].to_string())
        .unwrap_or_else(|| def.to_string())
}

fn main() {
    let paper = arg("paper-harness", "");
    if !paper.is_empty() {
        let run = match paper.as_str() {
            "composite" => {
                let n: usize = arg("rows", "100000").parse().unwrap_or(100_000);
                let trials: usize = arg("trials", "10").parse().unwrap_or(10);
                let lookups: usize = arg("lookups", "100").parse().unwrap_or(100);
                let out = arg("out", "results/db-sqlite-composite.json");
                genoid_export::paper::composite(n, trials, lookups, &out)
            }
            "workload" => {
                let n: usize = arg("rows", "200000").parse().unwrap_or(200_000);
                let reps: usize = arg("trials", "5").parse().unwrap_or(5);
                let lookups: usize = arg("lookups", "500").parse().unwrap_or(500);
                let mix: Vec<f64> = arg("mix", "0.8,0.15,0.05")
                    .split(',')
                    .filter_map(|s| s.parse().ok())
                    .collect();
                let mix = if mix.len() == 3 {
                    (mix[0], mix[1], mix[2])
                } else {
                    (0.8, 0.15, 0.05)
                };
                let out = arg("out", "results/workload-planning.json");
                let export = arg("export-ids", "");
                let export = if export.is_empty() {
                    None
                } else {
                    Some(export.as_str())
                };
                genoid_export::paper::workload(n, reps, lookups, mix, export, &out)
            }
            "workload-sweep" => {
                let n: usize = arg("rows", "200000").parse().unwrap_or(200_000);
                let reps: usize = arg("trials", "5").parse().unwrap_or(5);
                let lookups: usize = arg("lookups", "500").parse().unwrap_or(500);
                let out = arg("out", "results/workload-planning-sweep.json");
                genoid_export::paper::workload_sweep(n, reps, lookups, &out)
            }
            "workload-scale" => {
                let sizes: Vec<usize> = arg("rows", "50000,100000,200000,500000,1000000")
                    .split(',')
                    .filter_map(|s| s.trim().parse().ok())
                    .collect();
                let reps: usize = arg("trials", "3").parse().unwrap_or(3);
                let lookups: usize = arg("lookups", "200").parse().unwrap_or(200);
                let out = arg("out", "results/workload-planning-scale.json");
                genoid_export::paper::workload_scale(&sizes, reps, lookups, &out)
            }
            "joint" => {
                let n: usize = arg("rows", "200000").parse().unwrap_or(200_000);
                let trials: usize = arg("trials", "5").parse().unwrap_or(5);
                let out = arg("out", "results/joint-sampler.json");
                genoid_export::paper::joint_sampler(n, trials, &out)
            }
            "workload-zipf" => {
                let n: usize = arg("rows", "200000").parse().unwrap_or(200_000);
                let reps: usize = arg("trials", "5").parse().unwrap_or(5);
                let lookups: usize = arg("lookups", "500").parse().unwrap_or(500);
                let exponent: f64 = arg("exponent", "1.0").parse().unwrap_or(1.0);
                let out = arg("out", "results/workload-planning-zipf.json");
                genoid_export::paper::workload_zipf(n, reps, lookups, exponent, &out)
            }
            "workload-tenant4096" => {
                let n: usize = arg("rows", "200000").parse().unwrap_or(200_000);
                let reps: usize = arg("trials", "3").parse().unwrap_or(3);
                let lookups: usize = arg("lookups", "200").parse().unwrap_or(200);
                let out = arg("out", "results/workload-planning-tenant4096.json");
                genoid_export::paper::workload_tenant4096(n, reps, lookups, &out)
            }
            "pg-composite" => {
                let uri = arg("pg-uri", "postgresql://postgres@127.0.0.1:55432/postgres");
                let n: usize = arg("rows", "100000").parse().unwrap_or(100_000);
                let trials: usize = arg("trials", "3").parse().unwrap_or(3);
                let lookups: usize = arg("lookups", "100").parse().unwrap_or(100);
                let out = arg("out", "results/db-native-pg.json");
                genoid_export::paper::pg_composite(&uri, n, trials, lookups, &out)
            }
            "ablation" => {
                let n: usize = arg("rows", "500000").parse().unwrap_or(500_000);
                let out = arg("out", "results/ablation-single-parent.json");
                genoid_export::paper::ablation(n, &out)
            }
            "microshard" => {
                let n: usize = arg("rows", "200000").parse().unwrap_or(200_000);
                let reps: usize = arg("trials", "5").parse().unwrap_or(5);
                let lookups: usize = arg("lookups", "500").parse().unwrap_or(500);
                let burst: usize = arg("burst", "2000000").parse().unwrap_or(2_000_000);
                let out = arg("out", "results/microshard.json");
                genoid_export::paper::microshard(n, reps, lookups, burst, &out)
            }
            "direct" => {
                let n: usize = arg("rows", "20000").parse().unwrap_or(20_000);
                let out = arg("out", "results/direct-construction.json");
                genoid_export::paper::direct_construction(n, &out)
            }
            "cluster" => {
                let rows: usize = arg("rows", "100000").parse().unwrap_or(100_000);
                let trials: usize = arg("trials", "5").parse().unwrap_or(5);
                let probes: usize = arg("probes", "200").parse().unwrap_or(200);
                let migrate: usize = arg("migrate", "20000").parse().unwrap_or(20_000);
                let out = arg("out", "results/cluster-experiment.json");
                genoid_export::paper::cluster(rows, trials, probes, migrate, &out)
            }
            other => Err(format!("unknown paper harness: {other}")),
        };
        if let Err(e) = run {
            eprintln!("paper harness failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    let native_out = arg("pg-native-out", "");
    if !native_out.is_empty() {
        std::fs::create_dir_all("results").ok();
        std::fs::write(&native_out, genoid_export::pg::pg_native_sql()).expect("pg native sql");
        println!("wrote {native_out}");
        return;
    }
    let sweep_dir = arg("pg-sweep-dir", "");
    if !sweep_dir.is_empty() {
        let rows: usize = arg("rows", "100000").parse().unwrap_or(100_000);
        let sweep = genoid_export::pg::pg_position_sweep(rows).expect("pg sweep");
        std::fs::create_dir_all(&sweep_dir).expect("sweep dir");
        std::fs::write(format!("{sweep_dir}/sweep.sql"), &sweep.schema).expect("sweep.sql");
        for (name, csv) in &sweep.fixtures {
            std::fs::write(format!("{sweep_dir}/{name}.csv"), csv).expect("sweep csv");
        }
        println!("wrote {sweep_dir}/sweep.sql and 3 fixtures");
        return;
    }
    let cost_bench = arg("cost-bench", "");
    if !cost_bench.is_empty() {
        let rows: usize = arg("rows", "50000").parse().unwrap_or(50_000);
        let queries: usize = arg("queries", "200").parse().unwrap_or(200);
        let sqlite = arg("sqlite-results", "results/db-sqlite-composite.json");
        let report =
            genoid_export::cost::cost_model_bench(&sqlite, rows, queries).expect("cost bench");
        std::fs::create_dir_all("results").ok();
        std::fs::write("results/cost-model-bench.json", &report).expect("cost-bench");
        let v: serde_json::Value = serde_json::from_str(&report).unwrap();
        for key in ["prefix", "pinned"] {
            let row = &v[key];
            println!(
                "{}: smith range {:.1} ms, calibrated range {:.1} ms, measured {:.2}x, predicted {:.2}x",
                key,
                row["smith"]["rangeMs"].as_f64().unwrap(),
                row["calibrated"]["rangeMs"].as_f64().unwrap(),
                row["measuredRangeSpeedup"].as_f64().unwrap(),
                row["predicted"]["speedup"].as_f64().unwrap()
            );
        }
        println!("wrote results/cost-model-bench.json");
        return;
    }
    let cost_model = arg("cost-model", "");
    if !cost_model.is_empty() {
        let sqlite = arg("sqlite-results", "results/db-sqlite-composite.json");
        let pg = arg("pg-results", "results/db-native.json");
        let report = genoid_export::cost::cost_model_report(&sqlite, &pg).expect("cost model");
        std::fs::create_dir_all("results").ok();
        std::fs::write("results/cost-model.json", &report).expect("cost-model");
        let v: serde_json::Value = serde_json::from_str(&report).unwrap();
        for row in v["beforeAfter"].as_array().unwrap() {
            println!(
                "{}: smith {:.1} ms -> calibrated {:.1} ms ({:.2}x)",
                row["trace"].as_str().unwrap(),
                row["smith"]["expectedCostMs"].as_f64().unwrap(),
                row["calibrated"]["expectedCostMs"].as_f64().unwrap(),
                row["speedup"].as_f64().unwrap()
            );
        }
        println!("wrote results/cost-model.json");
        return;
    }
    let pg_layout = arg("pg-ddl", "");
    if !pg_layout.is_empty() {
        let layout = match pg_layout.as_str() {
            "multitenant" => genoid::multitenant_layout(),
            "eventsourcing" => genoid::eventsourcing_layout(),
            "conformance" => genoid::conformance_layout(),
            _ => genoid::dbkey_layout(),
        };
        let table = arg("pg-table", "genoid_events");
        let partition = arg("pg-partition", "");
        let part = if partition.is_empty() {
            None
        } else {
            Some(partition.as_str())
        };
        let mut sql = genoid_export::pg::pg_ddl(&layout, &table, part).expect("pg ddl");
        let n: usize = arg("pg-fixture", "0").parse().unwrap_or(0);
        if n > 0 {
            sql.push_str(&genoid_export::pg::pg_fixture(&layout, &table, n).expect("pg fixture"));
        }
        let out = arg("pg-out", "");
        if out.is_empty() {
            print!("{sql}");
        } else {
            std::fs::create_dir_all("results").ok();
            std::fs::write(&out, sql).expect("pg-out");
            println!("wrote {out}");
        }
        return;
    }
    let layout_bits = arg("layout-bits", "");
    if !layout_bits.is_empty() {
        let layout = match layout_bits.as_str() {
            "multitenant" => genoid::multitenant_layout(),
            "eventsourcing" => genoid::eventsourcing_layout(),
            _ => genoid::dbkey_layout(),
        };
        let want: usize = arg("bits", "10000000").parse().unwrap_or(10_000_000);
        let out = arg("out", "dist/struct-dbkey.bits.txt");
        let mut s = String::with_capacity(want);
        while s.len() < want {
            let id = genoid::gen_structured_single(&layout);
            s.push_str(
                &genoid_export::uuid_to_random_bits(&id, &layout)
                    .map_err(|e| e.to_string())
                    .unwrap(),
            );
        }
        s.truncate(want);
        std::fs::create_dir_all(std::path::Path::new(&out).parent().unwrap()).ok();
        std::fs::write(&out, s).expect("layout bits out");
        println!("wrote {out} ({want} bits)");
        return;
    }
    let bits_out = arg("bits-out", "");
    if !bits_out.is_empty() {
        let gib: f64 = arg("bits-gib", "1").parse().unwrap_or(1.0);
        let want = (gib * 1073741824.0) as usize;
        let mut n = want * 8 / 122 + 1;
        n = n.div_ceil(4) * 4;
        let file = std::fs::File::create(&bits_out).expect("bits-out: cannot create file");
        let mut w = std::io::BufWriter::with_capacity(8 << 20, file);
        let mut pool = genoid::GenoPool::new(256);
        let t0 = Instant::now();
        let bits = genoid_export::pack_stream(&mut || pool.next_id(), n, &mut w).unwrap();
        drop(w);
        println!(
            "wrote {} ({} uuids, {} bits) in {:.1}s",
            bits_out,
            n,
            bits,
            t0.elapsed().as_secs_f64()
        );
        return;
    }

    let rows: usize = arg("rows", "20000").parse().unwrap_or(20_000);
    let blob: usize = arg("blob-bytes", "64").parse().unwrap_or(64);
    let cache: i64 = arg("cache-mb", "16").parse().unwrap_or(16);
    let mode_arg = arg("mode", "both");
    let modes: Vec<&str> = if mode_arg == "both" {
        vec!["clustered", "secondary"]
    } else {
        vec![Box::leak(mode_arg.into_boxed_str()) as &str]
    };
    let arms = [
        "bigint_seq",
        "uuid_v4",
        "uuid_v7",
        "pg_uuid_v8",
        "ulid_v8",
        "genoid_v8",
        "genoid_structured",
        "genoid_shardfirst",
    ];
    let t0 = Instant::now();
    let mut summary = String::from("{\"arms\":[");
    let mut first = true;
    for mode in &modes {
        for arm in &arms {
            let r = genoid_export::run_arm_sqlite(arm, mode, rows, blob, cache);
            println!(
                "  {:18} {:9} {:>10.0} rows/s pages={} free={}",
                arm, mode, r.rows_per_sec, r.page_count, r.free_pages
            );
            if !first {
                summary.push(',');
            }
            first = false;
            summary.push_str(&format!(
                "{{\"arm\":\"{}\",\"mode\":\"{}\",\"rows\":{},\"rowsPerSec\":{:.1},\"pageCount\":{},\"pageBytes\":{},\"freePages\":{} }}",
                arm, mode, rows, r.rows_per_sec, r.page_count, r.page_bytes, r.free_pages
            ));
        }
    }
    summary.push_str("]}");
    std::fs::create_dir_all("results").ok();
    std::fs::write("results/db-sqlite.json", &summary).unwrap();
    println!(
        "wrote results/db-sqlite.json in {:.1}s",
        t0.elapsed().as_secs_f64()
    );
}
