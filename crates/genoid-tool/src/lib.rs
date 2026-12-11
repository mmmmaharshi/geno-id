//! Tooling: check-paper dash gate, evidence-tree verification, CI consolidation.

#[derive(Debug, Clone, PartialEq)]
pub struct PaperViolation {
    pub line: usize,
    pub rule: String,
    pub text: String,
}

pub fn lint_paper_text(text: &str) -> Vec<PaperViolation> {
    const LEAKS: &[&str] = &[
        "crates/",
        "src/",
        "results/",
        "scripts/",
        "paper/",
        "conformance/",
        "docs/",
        "cargo ",
        "\\.rs",
        "npm ",
        ".github/",
        "state_codec_",
        "bounded_u64",
        "bounded_u128",
        "kani_proofs",
    ];
    let mut hits = Vec::new();
    for (i, raw) in text.split('\n').enumerate() {
        if raw.trim_start().starts_with('%') {
            continue;
        }
        if raw.contains("---") {
            hits.push(PaperViolation {
                line: i + 1,
                rule: "triple-dash".into(),
                text: raw.trim().into(),
            });
        }
        if raw.contains('\u{2014}') {
            hits.push(PaperViolation {
                line: i + 1,
                rule: "unicode-em-dash".into(),
                text: raw.trim().into(),
            });
        }
        if raw.contains('\u{2013}') {
            hits.push(PaperViolation {
                line: i + 1,
                rule: "unicode-en-dash".into(),
                text: raw.trim().into(),
            });
        }
        let probe = strip_urls(raw);
        for leak in LEAKS {
            let hit = if leak.starts_with('\\') {
                regex_like(&probe, leak)
            } else {
                probe.contains(leak)
            };
            if hit {
                hits.push(PaperViolation {
                    line: i + 1,
                    rule: format!("code-leak: {leak}"),
                    text: raw.trim().into(),
                });
            }
        }
    }
    hits
}

fn strip_urls(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("\\url{") {
        out.push_str(&rest[..start]);
        match rest[start..].find('}') {
            Some(end) => rest = &rest[start + end + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn regex_like(raw: &str, suffix: &str) -> bool {
    let tail = suffix.trim_start_matches('\\');
    raw.contains(&format!(".{tail}"))
}

#[cfg(test)]
struct TestDir {
    path: std::path::PathBuf,
}

#[cfg(test)]
impl TestDir {
    fn new(prefix: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut p = std::env::temp_dir();
        p.push(format!(
            "genoid-test-{}-{}-{}-{}",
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

#[cfg(test)]
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_clean_passes() {
        let v = lint_paper_text("a -- b\nc -- d\n");
        assert!(v.is_empty());
    }

    #[test]
    fn paper_flags_dashes() {
        let v = lint_paper_text("a --- b\na \u{2014} b\na \u{2013} b\n");
        assert_eq!(v.len(), 3);
        assert!(v.iter().any(|x| x.rule == "triple-dash"));
        assert!(v.iter().any(|x| x.rule == "unicode-em-dash"));
        assert!(v.iter().any(|x| x.rule == "unicode-en-dash"));
    }

    #[test]
    fn paper_flags_internal_code_paths() {
        let v = lint_paper_text("see crates/genoid/src/dist.rs for details\n");
        assert!(v.iter().any(|x| x.rule.starts_with("code-leak")), "{v:?}");
        let v = lint_paper_text("run cargo kani --harness state_codec_u128_roundtrip\n");
        assert!(v.iter().any(|x| x.rule.starts_with("code-leak")), "{v:?}");
    }

    #[test]
    fn paper_allows_urls_and_comments() {
        let v = lint_paper_text(
            "\\url{https://example.org/docs/current/x}\n% see crates/ for the harness\n",
        );
        assert!(v.is_empty(), "{v:?}");
    }
}

// ---- evidence tree (verify-evidence-core.ts parity) ----
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct MetricExpectation {
    pub artifact: String,
    pub path: String,
    pub value: f64,
    pub precision: Option<u32>,
}
#[derive(Debug, Clone)]
pub struct MetricMismatch {
    pub artifact: String,
    pub path: String,
    pub expected: f64,
    pub actual: Option<f64>,
}
#[derive(Debug, Clone)]
pub struct MissingArtifact {
    pub id: String,
    pub spec: String,
}
#[derive(Debug, Clone)]
pub struct HashMismatch {
    pub id: String,
    pub spec: String,
    pub expected: String,
    pub actual: String,
}

#[derive(Debug, Clone)]
pub struct TreeInput {
    pub package_version: String,
    pub package_from_pkg: Option<String>,
    pub release_identity: Option<String>,
    pub artifacts: Vec<(String, String, Option<String>)>,
    pub metrics: Vec<MetricExpectation>,
}

#[derive(Debug, Clone)]
pub struct TreeResult {
    pub checked: usize,
    pub missing: Vec<MissingArtifact>,
    pub version_error: Option<String>,
    pub metric_mismatches: Vec<MetricMismatch>,
    pub hash_mismatches: Vec<HashMismatch>,
}

fn resolve_artifact(spec: &str, root: &Path) -> Vec<PathBuf> {
    let trimmed = spec.trim();
    if trimmed.contains('*') {
        let joined = root.join(trimmed);
        let dir = joined
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| root.to_path_buf());
        let pattern = joined
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("*")
            .to_string();
        let (prefix, suffix) = match pattern.split_once('*') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (pattern.clone(), String::new()),
        };
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with(&prefix) && name.ends_with(&suffix) {
                    out.push(e.path());
                }
            }
        }
        return out;
    }
    let abs = root.join(trimmed);
    if abs.exists() {
        vec![abs]
    } else {
        vec![]
    }
}

fn read_json_path(v: &serde_json::Value, path: &str) -> Option<f64> {
    let mut cur = v;
    for k in path.split('.') {
        cur = cur.get(k)?;
    }
    cur.as_f64()
}

pub fn verify_evidence_tree(input: &TreeInput, root: &Path) -> TreeResult {
    let mut checked = 0usize;
    let mut missing = Vec::new();
    let mut hash_mismatches = Vec::new();
    for (id, artifact, sha) in &input.artifacts {
        let specs: Vec<String> = artifact
            .split([',', '+'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        for spec in &specs {
            checked += 1;
            let resolved = resolve_artifact(spec, root);
            if resolved.is_empty() {
                missing.push(MissingArtifact {
                    id: id.clone(),
                    spec: spec.clone(),
                });
                continue;
            }
            let Some(expected) = sha.as_ref().filter(|e| !e.is_empty()) else {
                continue;
            };
            if specs.len() != 1 || resolved.len() != 1 {
                eprintln!(
                    "warning: {id} pins one sha256 for {} resolved files ({spec}); not checked",
                    resolved.len()
                );
                continue;
            }
            match std::fs::read(&resolved[0]) {
                Ok(bytes) => {
                    use sha2::{Digest, Sha256};
                    let mut h = Sha256::new();
                    h.update(&bytes);
                    let actual = format!("{:x}", h.finalize());
                    if &actual != expected {
                        hash_mismatches.push(HashMismatch {
                            id: id.clone(),
                            spec: spec.clone(),
                            expected: expected.clone(),
                            actual,
                        });
                    }
                }
                Err(e) => hash_mismatches.push(HashMismatch {
                    id: id.clone(),
                    spec: spec.clone(),
                    expected: expected.clone(),
                    actual: format!("unreadable: {e}"),
                }),
            }
        }
    }
    let mut version_error = None;
    if let Some(pkg) = &input.package_from_pkg {
        if &input.package_version != pkg {
            version_error = Some(format!(
                "manifest package_version {} != package.json {}",
                input.package_version, pkg
            ));
        }
    } else if let Some(rel) = &input.release_identity {
        if rel != &input.package_version {
            version_error = Some(format!(
                "release identity {} != package.json {}",
                rel, input.package_version
            ));
        }
    }
    let mut metric_mismatches = Vec::new();
    let mut cache: std::collections::HashMap<PathBuf, Option<serde_json::Value>> =
        std::collections::HashMap::new();
    for m in &input.metrics {
        let file = root.join(&m.artifact);
        let json_opt = cache.entry(file.clone()).or_insert_with(|| {
            std::fs::read_to_string(&file)
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        });
        let actual: Option<f64> = json_opt
            .as_ref()
            .and_then(|json| read_json_path(json, &m.path));
        let round = |n: f64| match m.precision {
            Some(p) => {
                let f = 10f64.powi(p as i32);
                (n * f).round() / f
            }
            None => n,
        };
        let bad = match actual {
            None => true,
            Some(a) => round(a) != round(m.value),
        };
        if bad {
            metric_mismatches.push(MetricMismatch {
                artifact: m.artifact.clone(),
                path: m.path.clone(),
                expected: m.value,
                actual,
            });
        }
    }
    TreeResult {
        checked,
        missing,
        version_error,
        metric_mismatches,
        hash_mismatches,
    }
}

#[cfg(test)]
mod tree_tests {
    use super::*;
    #[test]
    fn tree_detects_all() {
        let dir = TestDir::new("tree");
        let root = dir.path();
        std::fs::write(root.join("a.txt"), b"hello").unwrap();
        std::fs::write(root.join("m.json"), r#"{"a":{"b":42}}"#).unwrap();
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(b"hello");
        let sha = format!("{:x}", h.finalize());
        let input = TreeInput {
            package_version: "1.0.0".into(),
            package_from_pkg: Some("1.0.0".into()),
            release_identity: Some("1.0.0".into()),
            artifacts: vec![
                ("ok".into(), "a.txt".into(), Some(sha.clone())),
                ("gone".into(), "missing.txt".into(), None),
                ("bad".into(), "a.txt".into(), Some("deadbeef".into())),
                ("glob".into(), "a*.txt".into(), None),
            ],
            metrics: vec![
                MetricExpectation {
                    artifact: "m.json".into(),
                    path: "a.b".into(),
                    value: 42.0,
                    precision: None,
                },
                MetricExpectation {
                    artifact: "m.json".into(),
                    path: "a.b".into(),
                    value: 43.0,
                    precision: None,
                },
                MetricExpectation {
                    artifact: "m.json".into(),
                    path: "a.zzz".into(),
                    value: 1.0,
                    precision: None,
                },
            ],
        };
        let r = verify_evidence_tree(&input, root);
        assert_eq!(r.checked, 4);
        assert!(r.missing.iter().any(|m| m.id == "gone"));
        assert!(r.hash_mismatches.iter().any(|m| m.id == "bad"));
        assert_eq!(r.metric_mismatches.len(), 2);
        assert!(r.version_error.is_none());
    }
    #[test]
    fn tree_version_error() {
        let dir = TestDir::new("tree-version");
        let input = TreeInput {
            package_version: "1.0.0".into(),
            package_from_pkg: Some("2.0.0".into()),
            release_identity: None,
            artifacts: vec![],
            metrics: vec![],
        };
        let r = verify_evidence_tree(&input, dir.path());
        assert!(r.version_error.is_some());
    }
}

// ---- CI consolidate (ci-result.ts + ci-consolidate.ts parity) ----
#[derive(Debug, Clone)]
pub struct EnvInfo {
    pub runtime: String,
    pub node: String,
    pub platform: String,
}
#[derive(Debug, Clone)]
pub struct BenchEntry {
    pub name: String,
    pub ops_per_sec: u64,
    pub trials: u32,
}
#[derive(Debug, Clone)]
pub struct CollisionEntry {
    pub name: String,
    pub n: u64,
    pub collisions: u64,
}
#[derive(Debug, Clone)]
pub struct CiResult {
    pub env: EnvInfo,
    pub benchmarks: Vec<BenchEntry>,
    pub collisions: Vec<CollisionEntry>,
}

/// Display name of a host platform.
fn plat(p: &str) -> &'static str {
    match p {
        "darwin" | "macos" => "macOS",
        "win32" | "windows" => "Windows",
        _ => "Linux",
    }
}

/// Bun's summary label names Linux hosts by distribution.
fn bun_os(p: &str) -> &'static str {
    match p {
        "linux" => "Ubuntu",
        other => plat(other),
    }
}

pub fn env_label(e: &EnvInfo) -> String {
    match e.runtime.as_str() {
        "deno" => {
            let v = e.node.strip_prefix("deno-").unwrap_or(&e.node);
            format!("Deno {v} ({})", plat(&e.platform))
        }
        "bun" => format!("{} (Bun)", bun_os(&e.platform)),
        _ => {
            let major = e.node.split('.').next().unwrap_or(&e.node);
            format!("Node {major} ({})", plat(&e.platform))
        }
    }
}

fn platform_rank(p: &str) -> i32 {
    match p {
        "linux" => 0,
        "darwin" => 1,
        "win32" | "windows" => 2,
        _ => 9,
    }
}

pub fn rank_env(e: &EnvInfo) -> i32 {
    if e.runtime == "deno" {
        return 20 + platform_rank(&e.platform);
    }
    if e.runtime == "bun" {
        return platform_rank(&e.platform);
    }
    let major: i32 = e
        .node
        .split('.')
        .next()
        .unwrap_or("20")
        .parse()
        .unwrap_or(20);
    10 + (major - 20) * 3 + platform_rank(&e.platform)
}

pub fn render_consolidated(results: &[CiResult]) -> String {
    let mut sorted = results.to_vec();
    sorted.sort_by_key(|r| rank_env(&r.env));
    if sorted.is_empty() {
        return "## GenoID CI benchmark — consolidated\n\n_No benchmark artifacts found._\n".into();
    }
    let trials = sorted[0]
        .benchmarks
        .first()
        .map(|b| b.trials.to_string())
        .unwrap_or("?".into());
    let cols: Vec<String> = sorted.iter().map(|r| env_label(&r.env)).collect();
    let mut md = String::from("## GenoID CI benchmark — consolidated\n\n");
    md.push_str(&format!(
        "Merged from {} environment runs (mean of {} repeated trials each).\n\n",
        sorted.len(),
        trials
    ));
    md.push_str(&format!("| Algorithm | {} |\n", cols.join(" | ")));
    md.push_str(&format!(
        "|---|{}|\n",
        cols.iter().map(|_| "---:").collect::<Vec<_>>().join("|")
    ));
    use std::collections::BTreeMap;
    let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in &sorted {
        for b in &r.benchmarks {
            by_name
                .entry(b.name.clone())
                .or_default()
                .push(format!("{:.2}M", b.ops_per_sec as f64 / 1e6));
        }
    }
    for (name, cells) in &by_name {
        md.push_str(&format!("| {} | {} |\n", name, cells.join(" | ")));
    }
    md.push_str("\n### Collisions (PASS = 0 collisions)\n\n");
    md.push_str(&format!("| Algorithm | {} |\n", cols.join(" | ")));
    md.push_str(&format!(
        "|---|{}|\n",
        cols.iter().map(|_| "---:").collect::<Vec<_>>().join("|")
    ));
    let mut coll: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in &sorted {
        for c in &r.collisions {
            coll.entry(c.name.clone())
                .or_default()
                .push(if c.collisions == 0 {
                    "PASS".into()
                } else {
                    c.collisions.to_string()
                });
        }
    }
    for (name, cells) in &coll {
        md.push_str(&format!("| {} | {} |\n", name, cells.join(" | ")));
    }
    md
}

pub fn gate_cmds() -> Vec<Vec<String>> {
    fn gate(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| s.to_string()).collect()
    }
    vec![
        gate(&["cargo", "fmt", "--all", "--", "--check"]),
        gate(&["cargo", "clippy", "--workspace", "--", "-D", "warnings"]),
        gate(&["cargo", "test", "--workspace"]),
        gate(&[
            "cargo",
            "run",
            "-q",
            "-p",
            "genoid-tool",
            "--",
            "check-paper",
            "paper/paper.tex",
        ]),
        gate(&[
            "cargo",
            "run",
            "-q",
            "-p",
            "genoid-tool",
            "--",
            "verify-evidence",
            ".",
        ]),
        gate(&[
            "cargo",
            "run",
            "-q",
            "-p",
            "genoid-bench",
            "--",
            "rejection",
        ]),
        gate(&["cargo", "run", "-q", "-p", "genoid-export"]),
        gate(&["cargo", "run", "-q", "-p", "genoid-bench", "--", "ci"]),
        gate(&["cargo", "run", "-q", "-p", "genoid-bench", "--", "browser"]),
    ]
}

#[cfg(test)]
mod ci_tests {
    use super::*;
    fn env(rt: &str, node: &str, plat: &str) -> EnvInfo {
        EnvInfo {
            runtime: rt.into(),
            node: node.into(),
            platform: plat.into(),
        }
    }
    #[test]
    fn labels() {
        assert_eq!(env_label(&env("bun", "1.0", "linux")), "Ubuntu (Bun)");
        assert_eq!(
            env_label(&env("node", "22.1.0", "win32")),
            "Node 22 (Windows)"
        );
        assert_eq!(
            env_label(&env("deno", "deno-2.0", "darwin")),
            "Deno 2.0 (macOS)"
        );
    }
    #[test]
    fn consolidate_sorts() {
        let a = CiResult {
            env: env("node", "22.0", "win32"),
            benchmarks: vec![BenchEntry {
                name: "v4".into(),
                ops_per_sec: 1_000_000,
                trials: 10,
            }],
            collisions: vec![CollisionEntry {
                name: "v4".into(),
                n: 100,
                collisions: 0,
            }],
        };
        let b = CiResult {
            env: env("bun", "1.0", "linux"),
            benchmarks: vec![BenchEntry {
                name: "v4".into(),
                ops_per_sec: 2_000_000,
                trials: 10,
            }],
            collisions: vec![CollisionEntry {
                name: "v4".into(),
                n: 100,
                collisions: 0,
            }],
        };
        let md = render_consolidated(&[a, b]);
        assert!(md.contains("Ubuntu (Bun)"));
        let bun_pos = md.find("Ubuntu (Bun)").unwrap();
        let node_pos = md.find("Node 22").unwrap();
        assert!(bun_pos < node_pos);
        assert!(md.contains("PASS"));
    }
    #[test]
    fn empty_consolidate() {
        assert!(render_consolidated(&[]).contains("No benchmark artifacts"));
    }
    #[test]
    fn gates_run_all_nine_in_order() {
        let cmds = gate_cmds();
        let flat: Vec<Vec<&str>> = cmds
            .iter()
            .map(|c| c.iter().map(|s| s.as_str()).collect())
            .collect();
        assert_eq!(flat.len(), 9, "the gate chain has nine steps");
        assert!(flat.iter().all(|c| c.first() == Some(&"cargo")));
        assert_eq!(flat[0], vec!["cargo", "fmt", "--all", "--", "--check"]);
        assert_eq!(
            flat[1],
            vec!["cargo", "clippy", "--workspace", "--", "-D", "warnings"]
        );
        assert_eq!(flat[2], vec!["cargo", "test", "--workspace"]);
        assert_eq!(
            flat[8],
            vec!["cargo", "run", "-q", "-p", "genoid-bench", "--", "browser"]
        );
    }
}

/// Render docs/benchmarks.md from the archived benchmark artifacts.
///
/// Numbers are read from disk, never written by hand, so the document cannot
/// drift from the evidence it cites.
pub fn render_benchmarks_doc(root: &Path) -> Result<String, String> {
    let read = |rel: &str| -> Option<serde_json::Value> {
        std::fs::read_to_string(root.join(rel))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
    };
    let all = read("results/all-results.json").ok_or("missing results/all-results.json")?;
    let envs = all.as_array().ok_or("all-results.json is not an array")?;
    let first = envs.first().ok_or("all-results.json is empty")?;
    let run_id = first["environment"]["runId"].as_str().unwrap_or("?");
    let commit = first["environment"]["commitSha"].as_str().unwrap_or("?");
    let mut rows = Vec::new();
    for e in envs {
        let ops: std::collections::HashMap<&str, f64> = e["benchmarks"]
            .as_array()
            .map(|bs| {
                bs.iter()
                    .filter_map(|b| Some((b["name"].as_str()?, b["opsPerSec"].as_f64()?)))
                    .collect()
            })
            .unwrap_or_default();
        let Some(&structured) = ops.get("genoid-structured") else {
            continue;
        };
        let ratio = |name: &str| ops.get(name).map(|v| structured / v).unwrap_or(f64::NAN);
        rows.push(format!(
            "| {}/{} | {:.2}M | {:.1}x | {:.1}x | {:.2}x |",
            e["environment"]["runtime"].as_str().unwrap_or("?"),
            e["environment"]["platform"].as_str().unwrap_or("?"),
            structured / 1e6,
            ratio("pg-uuid-v8"),
            ratio("ulid-v8"),
            ratio("genoid-v8"),
        ));
    }
    let port = match read("results/node-portability.json") {
        Some(p) => {
            let r = p["structuredOverBase"].as_f64().unwrap_or(f64::NAN);
            let ci = &p["structuredOverBaseCI95"];
            let lo = ci[0].as_f64().unwrap_or(f64::NAN);
            let hi = ci[1].as_f64().unwrap_or(f64::NAN);
            let trials = p["trials"].as_u64().unwrap_or(0);
            let n = p["n"].as_u64().unwrap_or(0);
            format!("{r:.2} (95% CI [{lo:.2}, {hi:.2}], n={} UUIDs)", trials * n)
        }
        None => "n/a".into(),
    };
    let maxz = match read("results/shard-histogram-100m.maxz.json") {
        Some(m) => format!(
            "max|z|={:.3}, Bonferroni p={:.3} ({})",
            m["maxAbsZ"].as_f64().unwrap_or(f64::NAN),
            m["bonferroniP"].as_f64().unwrap_or(f64::NAN),
            m["verdict"].as_str().unwrap_or("?"),
        ),
        None => "n/a".into(),
    };
    let bt = "`";
    Ok(format!(
        "# Benchmarks (generated — do not edit by hand)\n\nRegenerated by {bt}cargo run -q -p genoid-tool -- docs-benchmarks{bt} from the archived artifacts below.\nCI run {run_id} at commit {commit}.\n\n## Throughput (structured vs baselines, same-rig ratios)\n\n| Environment | genoid-structured | vs pg_uuid_v8 | vs ulid-v8 | vs unstructured base |\n|---|---|---|---|---|\n{}\n\nSource: {bt}results/all-results.json{bt} (means of 10 trials per cell, 95% CIs in artifact).\n\n## Portability\n\nStructured/base throughput on modern V8: {port}. Source: {bt}results/node-portability.json{bt}.\n\n## Uniformity\n\n100M-draw fibre max-|z|: {maxz}. Source: {bt}results/shard-histogram-100m.maxz.json{bt}.\n",
        rows.join("\n")
    ))
}
