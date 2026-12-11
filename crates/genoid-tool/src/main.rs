//! genoid-tool CLI: Rust ports of check-paper.ts and verify-evidence.ts.
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    match cmd {
        "check-paper" => {
            let path = args
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("paper/paper.tex"));
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
                eprintln!("cannot read {}: {}", path.display(), e);
                std::process::exit(2);
            });
            let hits = genoid_tool::lint_paper_text(&text);
            if hits.is_empty() {
                println!("paper.tex clean");
            } else {
                for h in &hits {
                    eprintln!("{}: {}: {}", h.line, h.rule, h.text);
                }
                std::process::exit(1);
            }
        }
        "docs-benchmarks" => {
            let root = args
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            match genoid_tool::render_benchmarks_doc(&root) {
                Ok(doc) => {
                    let out = root.join("docs/benchmarks.md");
                    std::fs::create_dir_all(out.parent().unwrap()).ok();
                    std::fs::write(&out, doc).unwrap_or_else(|e| {
                        eprintln!("cannot write {}: {}", out.display(), e);
                        std::process::exit(2);
                    });
                    println!("wrote {}", out.display());
                }
                Err(e) => {
                    eprintln!("docs-benchmarks failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        "verify-evidence" => {
            let root = args
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let manifest_path = root.join("results/artifact-manifest.json");
            let text = std::fs::read_to_string(&manifest_path).unwrap_or_else(|_| {
                eprintln!(
                    "EVIDENCE VERIFICATION FAILED: missing {}",
                    manifest_path.display()
                );
                std::process::exit(1);
            });
            let manifest: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| {
                eprintln!("EVIDENCE VERIFICATION FAILED: bad manifest JSON: {}", e);
                std::process::exit(1);
            });
            let pkg: serde_json::Value = std::fs::read_to_string(root.join("package.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or(serde_json::Value::Null);
            let artifacts = manifest
                .get("artifacts")
                .and_then(|a| a.as_object())
                .cloned()
                .unwrap_or_default();
            let entries: Vec<(String, String, Option<String>)> = artifacts
                .into_iter()
                .map(|(id, v)| {
                    let spec = v
                        .get("artifact")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_string();
                    let sha = v
                        .get("sha256")
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string());
                    (id, spec, sha)
                })
                .collect();
            let metrics: Vec<genoid_tool::MetricExpectation> = manifest
                .get("metrics")
                .and_then(|m| m.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| {
                            Some(genoid_tool::MetricExpectation {
                                artifact: m.get("artifact")?.as_str()?.to_string(),
                                path: m.get("path")?.as_str()?.to_string(),
                                value: m.get("value")?.as_f64()?,
                                precision: m
                                    .get("precision")
                                    .and_then(|p| p.as_u64())
                                    .map(|p| p as u32),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let input = genoid_tool::TreeInput {
                package_version: manifest
                    .get("package_version")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string(),
                package_from_pkg: pkg
                    .get("version")
                    .and_then(|s| s.as_str())
                    .map(|s| s.to_string()),
                release_identity: manifest
                    .get("notes")
                    .and_then(|n| n.get("release_identity"))
                    .and_then(|r| r.get("package_version"))
                    .and_then(|s| s.as_str())
                    .map(|s| s.to_string()),
                artifacts: entries,
                metrics,
            };
            let r = genoid_tool::verify_evidence_tree(&input, &root);
            if let Some(e) = &r.version_error {
                eprintln!("EVIDENCE VERIFICATION FAILED: {}", e);
                std::process::exit(1);
            }
            for m in &r.missing {
                eprintln!("  MISSING {}: {}", m.id, m.spec);
            }
            if !r.missing.is_empty() {
                eprintln!(
                    "EVIDENCE VERIFICATION FAILED: {} of {} mapped artifacts are missing",
                    r.missing.len(),
                    r.checked
                );
                std::process::exit(1);
            }
            for h in &r.hash_mismatches {
                eprintln!(
                    "  HASH MISMATCH {}: {} expected={} actual={}",
                    h.id, h.spec, h.expected, h.actual
                );
            }
            if !r.hash_mismatches.is_empty() {
                eprintln!("EVIDENCE VERIFICATION FAILED: {} pinned artifact(s) failed content-hash verification", r.hash_mismatches.len());
                std::process::exit(1);
            }
            for m in &r.metric_mismatches {
                eprintln!(
                    "  METRIC DRIFT {}:{} claim={} actual={:?}",
                    m.artifact, m.path, m.expected, m.actual
                );
            }
            if !r.metric_mismatches.is_empty() {
                eprintln!("EVIDENCE VERIFICATION FAILED: {} manifest metric claim(s) drifted from their artifacts", r.metric_mismatches.len());
                std::process::exit(1);
            }
            println!(
                "EVIDENCE VERIFIED: {} artifacts present, {} metric claims checked",
                r.checked,
                input.metrics.len()
            );
        }
        "consolidate" => {
            let dir = args.get(2).map(|s| s.as_str()).unwrap_or("combined");
            let dir = std::path::PathBuf::from(dir);
            let mut results = Vec::new();
            let mut stack = vec![dir];
            while let Some(d) = stack.pop() {
                if let Ok(rd) = std::fs::read_dir(&d) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_dir() {
                            stack.push(p);
                        } else if p.file_name().and_then(|s| s.to_str())
                            == Some("bench-ci-results.json")
                        {
                            if let Ok(text) = std::fs::read_to_string(&p) {
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                                    let env = v.get("environment");
                                    let e = genoid_tool::EnvInfo {
                                        runtime: env
                                            .and_then(|e| e.get("runtime"))
                                            .and_then(|s| s.as_str())
                                            .unwrap_or("rust")
                                            .to_string(),
                                        node: env
                                            .and_then(|e| e.get("node"))
                                            .and_then(|s| s.as_str())
                                            .unwrap_or("")
                                            .to_string(),
                                        platform: env
                                            .and_then(|e| e.get("platform"))
                                            .and_then(|s| s.as_str())
                                            .unwrap_or("")
                                            .to_string(),
                                    };
                                    let benches = v
                                        .get("benchmarks")
                                        .and_then(|b| b.as_array())
                                        .map(|arr| {
                                            arr.iter()
                                                .filter_map(|b| {
                                                    Some(genoid_tool::BenchEntry {
                                                        name: b.get("name")?.as_str()?.to_string(),
                                                        ops_per_sec: b
                                                            .get("opsPerSec")?
                                                            .as_u64()?,
                                                        trials: b
                                                            .get("trials")
                                                            .and_then(|t| t.as_u64())
                                                            .unwrap_or(0)
                                                            as u32,
                                                    })
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    let colls = v
                                        .get("collisions")
                                        .and_then(|c| c.as_array())
                                        .map(|arr| {
                                            arr.iter()
                                                .filter_map(|c| {
                                                    Some(genoid_tool::CollisionEntry {
                                                        name: c.get("name")?.as_str()?.to_string(),
                                                        n: c.get("n")
                                                            .and_then(|n| n.as_u64())
                                                            .unwrap_or(0),
                                                        collisions: c
                                                            .get("collisions")
                                                            .and_then(|n| n.as_u64())
                                                            .unwrap_or(0),
                                                    })
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    results.push(genoid_tool::CiResult {
                                        env: e,
                                        benchmarks: benches,
                                        collisions: colls,
                                    });
                                } else {
                                    eprintln!("failed to parse {}, skipping", p.display());
                                }
                            }
                        }
                    }
                }
            }
            let md = genoid_tool::render_consolidated(&results);
            std::fs::create_dir_all("dist").ok();
            std::fs::write("results/all-summary.md", &md).unwrap();
            println!("{}", md);
        }
        "gates" => {
            for cmd in genoid_tool::gate_cmds() {
                let label = cmd.join(" ");
                println!("==> {}", label);
                let status = std::process::Command::new(&cmd[0])
                    .args(&cmd[1..])
                    .status()
                    .unwrap_or_else(|e| {
                        eprintln!("gate failed to start '{}': {}", label, e);
                        std::process::exit(1);
                    });
                if !status.success() {
                    eprintln!("gate FAILED ({}): {}", status, label);
                    std::process::exit(1);
                }
            }
            println!("ALL GATES PASSED");
        }
        _ => {
            eprintln!("usage: genoid-tool <check-paper [path] | verify-evidence [root] | consolidate [dir] | gates>");
            std::process::exit(2);
        }
    }
}
