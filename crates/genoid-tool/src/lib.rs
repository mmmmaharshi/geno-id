//! Tooling port: check-paper dash gate, evidence manifest, readStructured.
//! Ports src/scripts/check-paper.ts, src/evidence-manifest.ts (+core verify),
//! and the readStructured consumer path from src/index.ts.

use genoid::{get_field_value, V8Layout};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct PaperViolation {
    pub line: usize,
    pub rule: String,
    pub text: String,
}

pub fn lint_paper_text(text: &str) -> Vec<PaperViolation> {
    let mut hits = Vec::new();
    for (i, raw) in text.split('\n').enumerate() {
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
    }
    hits
}

// --- evidence manifest ---
#[derive(Debug, Clone)]
pub struct Env {
    pub runtime: String,
    pub runtime_version: String,
    pub platform: String,
    pub arch: String,
}
#[derive(Debug, Clone)]
pub struct Artifact {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}
#[derive(Debug, Clone)]
pub struct Claim {
    pub id: String,
    pub statement: String,
    pub artifacts: Vec<Artifact>,
}
#[derive(Debug, Clone)]
pub struct ManifestInput {
    pub commit: String,
    pub source: String,
    pub command: String,
    pub env: Env,
    pub claims: Vec<Claim>,
}
#[derive(Debug, Clone)]
pub struct Manifest {
    pub commit: String,
    pub source_hash: String,
    pub command: String,
    pub env: Env,
    pub claims: Vec<Claim>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManifestError {
    pub code: String,
    pub msg: String,
}

pub fn create_manifest(input: &ManifestInput) -> Result<Manifest, ManifestError> {
    if input.commit.trim().is_empty() {
        return Err(ManifestError {
            code: "missing-implementation".into(),
            msg: "implementationCommit is required".into(),
        });
    }
    if input.source.trim().is_empty() {
        return Err(ManifestError {
            code: "missing-source".into(),
            msg: "source is required".into(),
        });
    }
    if input.command.trim().is_empty() {
        return Err(ManifestError {
            code: "missing-command".into(),
            msg: "command is required".into(),
        });
    }
    if input.claims.is_empty() {
        return Err(ManifestError {
            code: "missing-claims".into(),
            msg: "at least one claim is required".into(),
        });
    }
    for c in &input.claims {
        if c.artifacts.is_empty() {
            return Err(ManifestError {
                code: "missing-artifacts".into(),
                msg: format!("claim {} has no artifacts", c.id),
            });
        }
    }
    let mut h = Sha256::new();
    h.update(input.source.as_bytes());
    let source_hash = format!("{:x}", h.finalize());
    Ok(Manifest {
        commit: input.commit.clone(),
        source_hash,
        command: input.command.clone(),
        env: input.env.clone(),
        claims: input.claims.clone(),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum ArtifactState {
    Verified {
        path: String,
    },
    Missing {
        path: String,
    },
    Mismatch {
        path: String,
        expected: String,
        actual: Option<String>,
    },
}

pub fn verify_artifacts(
    manifest: &Manifest,
    read: impl Fn(&str) -> Option<(u64, String)>,
) -> Vec<ArtifactState> {
    let mut out = Vec::new();
    for claim in &manifest.claims {
        for a in &claim.artifacts {
            match read(&a.path) {
                None => out.push(ArtifactState::Missing {
                    path: a.path.clone(),
                }),
                Some((bytes, sha)) => {
                    if sha != a.sha256 || bytes != a.bytes {
                        out.push(ArtifactState::Mismatch {
                            path: a.path.clone(),
                            expected: a.sha256.clone(),
                            actual: Some(sha),
                        });
                    } else {
                        out.push(ArtifactState::Verified {
                            path: a.path.clone(),
                        });
                    }
                }
            }
        }
    }
    out
}

// --- readStructured consumer path ---
pub fn read_structured(uuid: &str, layout: &V8Layout) -> Result<HashMap<String, u128>, String> {
    let b = genoid::uuid_to_bytes(uuid)?;
    let mut map = HashMap::new();
    for f in &layout.fields {
        map.insert(f.name.clone(), get_field_value(&b, f));
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use genoid::*;

    fn env() -> Env {
        Env {
            runtime: "rust".into(),
            runtime_version: "1.97".into(),
            platform: "test".into(),
            arch: "x64".into(),
        }
    }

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
    fn manifest_rejects_empty() {
        let bad = ManifestInput {
            commit: "".into(),
            source: "s".into(),
            command: "c".into(),
            env: env(),
            claims: vec![Claim {
                id: "a".into(),
                statement: "s".into(),
                artifacts: vec![Artifact {
                    path: "p".into(),
                    sha256: "h".into(),
                    bytes: 1,
                }],
            }],
        };
        assert_eq!(
            create_manifest(&bad).unwrap_err().code,
            "missing-implementation"
        );
        let bad2 = ManifestInput {
            commit: "c".into(),
            source: "s".into(),
            command: "c".into(),
            env: env(),
            claims: vec![],
        };
        assert_eq!(create_manifest(&bad2).unwrap_err().code, "missing-claims");
    }

    #[test]
    fn manifest_hashes_source() {
        let inp = ManifestInput {
            commit: "abc".into(),
            source: "hello".into(),
            command: "run".into(),
            env: env(),
            claims: vec![Claim {
                id: "a".into(),
                statement: "s".into(),
                artifacts: vec![Artifact {
                    path: "p".into(),
                    sha256: "h".into(),
                    bytes: 1,
                }],
            }],
        };
        let m = create_manifest(&inp).unwrap();
        assert_eq!(
            m.source_hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn verify_detects_states() {
        let m = Manifest {
            commit: "c".into(),
            source_hash: "h".into(),
            command: "r".into(),
            env: env(),
            claims: vec![Claim {
                id: "a".into(),
                statement: "s".into(),
                artifacts: vec![
                    Artifact {
                        path: "ok".into(),
                        sha256: "aa".into(),
                        bytes: 2,
                    },
                    Artifact {
                        path: "gone".into(),
                        sha256: "bb".into(),
                        bytes: 1,
                    },
                    Artifact {
                        path: "bad".into(),
                        sha256: "cc".into(),
                        bytes: 1,
                    },
                ],
            }],
        };
        let states = verify_artifacts(&m, |p| match p {
            "ok" => Some((2, "aa".into())),
            "bad" => Some((1, "zz".into())),
            _ => None,
        });
        assert!(states.contains(&ArtifactState::Verified { path: "ok".into() }));
        assert!(states.contains(&ArtifactState::Missing {
            path: "gone".into()
        }));
        assert!(matches!(&states[2], ArtifactState::Mismatch { .. }));
    }

    #[test]
    fn structured_roundtrip() {
        let layout = dbkey_layout();
        let id = gen_structured_single(&layout);
        let map = read_structured(&id, &layout).unwrap();
        assert!(map.contains_key("shard"));
        assert!(map.contains_key("counter"));
        let shard = map["shard"];
        assert!((1..=5).contains(&shard), "shard={}", shard);
    }
}

// ---- evidence tree (verify-evidence-core.ts parity) ----
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct MetricExpectation { pub artifact: String, pub path: String, pub value: f64, pub precision: Option<u32> }
#[derive(Debug, Clone)]
pub struct MetricMismatch { pub artifact: String, pub path: String, pub expected: f64, pub actual: Option<f64> }
#[derive(Debug, Clone)]
pub struct MissingArtifact { pub id: String, pub spec: String }
#[derive(Debug, Clone)]
pub struct HashMismatch { pub id: String, pub spec: String, pub expected: String, pub actual: String }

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
        let dir = joined.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| root.to_path_buf());
        let pattern = joined.file_name().and_then(|s| s.to_str()).unwrap_or("*").to_string();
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
    if abs.exists() { vec![abs] } else { vec![] }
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
        let specs: Vec<String> = artifact.split([',', '+']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        for spec in &specs {
            checked += 1;
            let resolved = resolve_artifact(spec, root);
            if resolved.is_empty() {
                missing.push(MissingArtifact { id: id.clone(), spec: spec.clone() });
                continue;
            }
            if let Some(expected) = sha {
                if !expected.is_empty() && specs.len() == 1 && resolved.len() == 1 && !spec.contains('*') {
                    if let Ok(bytes) = std::fs::read(&resolved[0]) {
                        use sha2::{Digest, Sha256};
                        let mut h = Sha256::new();
                        h.update(&bytes);
                        let actual = format!("{:x}", h.finalize());
                        if &actual != expected {
                            hash_mismatches.push(HashMismatch { id: id.clone(), spec: spec.clone(), expected: expected.clone(), actual });
                        }
                    }
                }
            }
        }
    }
    let mut version_error = None;
    if let Some(pkg) = &input.package_from_pkg {
        if &input.package_version != pkg {
            version_error = Some(format!("manifest package_version {} != package.json {}", input.package_version, pkg));
        }
    } else if let Some(rel) = &input.release_identity {
        if rel != &input.package_version {
            version_error = Some(format!("release identity {} != package.json {}", rel, input.package_version));
        }
    }
    let mut metric_mismatches = Vec::new();
    for m in &input.metrics {
        let file = root.join(&m.artifact);
        let mut actual: Option<f64> = None;
        if file.exists() {
            if let Ok(text) = std::fs::read_to_string(&file) {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                    actual = read_json_path(&json, &m.path);
                }
            }
        }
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
            metric_mismatches.push(MetricMismatch { artifact: m.artifact.clone(), path: m.path.clone(), expected: m.value, actual });
        }
    }
    TreeResult { checked, missing, version_error, metric_mismatches, hash_mismatches }
}

#[cfg(test)]
mod tree_tests {
    use super::*;
    #[test]
    fn tree_detects_all() {
        let dir = tempfile::tempdir().unwrap();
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
                MetricExpectation { artifact: "m.json".into(), path: "a.b".into(), value: 42.0, precision: None },
                MetricExpectation { artifact: "m.json".into(), path: "a.b".into(), value: 43.0, precision: None },
                MetricExpectation { artifact: "m.json".into(), path: "a.zzz".into(), value: 1.0, precision: None },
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
        let dir = tempfile::tempdir().unwrap();
        let input = TreeInput { package_version: "1.0.0".into(), package_from_pkg: Some("2.0.0".into()), release_identity: None, artifacts: vec![], metrics: vec![] };
        let r = verify_evidence_tree(&input, dir.path());
        assert!(r.version_error.is_some());
    }
}

// ---- CI consolidate (ci-result.ts + ci-consolidate.ts parity) ----
#[derive(Debug, Clone)]
pub struct EnvInfo { pub runtime: String, pub node: String, pub platform: String }
#[derive(Debug, Clone)]
pub struct BenchEntry { pub name: String, pub ops_per_sec: u64, pub trials: u32 }
#[derive(Debug, Clone)]
pub struct CollisionEntry { pub name: String, pub n: u64, pub collisions: u64 }
#[derive(Debug, Clone)]
pub struct CiResult { pub env: EnvInfo, pub benchmarks: Vec<BenchEntry>, pub collisions: Vec<CollisionEntry> }

pub fn env_label(e: &EnvInfo) -> String {
    fn plat(p: &str) -> &str {
        match p {
            "darwin" | "macos" => "macOS",
            "win32" | "windows" => "Windows",
            _ => "Linux",
        }
    }
    if e.runtime == "deno" {
        let v = e.node.strip_prefix("deno-").unwrap_or(&e.node);
        return format!("Deno {} ({})", v, plat(&e.platform));
    }
    if e.runtime != "bun" {
        let major = e.node.split('.').next().unwrap_or(&e.node);
        return format!("Node {} ({})", major, plat(&e.platform));
    }
    let os = match e.platform.as_str() {
        "linux" => "Ubuntu",
        "darwin" | "macos" => "macOS",
        "windows" => "Windows",
        _ => "Windows",
    };
    format!("{} (Bun)", os)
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
    if e.runtime == "deno" { return 20 + platform_rank(&e.platform); }
    if e.runtime == "bun" {
        return match e.platform.as_str() {
            "linux" => 0,
            "darwin" => 1,
            "win32" => 2,
            _ => 9,
        };
    }
    let major: i32 = e.node.split('.').next().unwrap_or("20").parse().unwrap_or(20);
    10 + (major - 20) * 3 + platform_rank(&e.platform)
}

pub fn render_consolidated(results: &[CiResult]) -> String {
    let mut sorted = results.to_vec();
    sorted.sort_by_key(|r| rank_env(&r.env));
    if sorted.is_empty() {
        return "## GenoID CI benchmark — consolidated\n\n_No benchmark artifacts found._\n".into();
    }
    let trials = sorted[0].benchmarks.first().map(|b| b.trials.to_string()).unwrap_or("?".into());
    let cols: Vec<String> = sorted.iter().map(|r| env_label(&r.env)).collect();
    let mut md = String::from("## GenoID CI benchmark — consolidated\n\n");
    md.push_str(&format!("Merged from {} environment runs (mean of {} repeated trials each).\n\n", sorted.len(), trials));
    md.push_str(&format!("| Algorithm | {} |\n", cols.join(" | ")));
    md.push_str(&format!("|---|{}|\n", cols.iter().map(|_| "---:").collect::<Vec<_>>().join("|")));
    use std::collections::BTreeMap;
    let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in &sorted {
        for b in &r.benchmarks {
            by_name.entry(b.name.clone()).or_default().push(format!("{:.2}M", b.ops_per_sec as f64 / 1e6));
        }
    }
    for (name, cells) in &by_name {
        md.push_str(&format!("| {} | {} |\n", name, cells.join(" | ")));
    }
    md.push_str("\n### Collisions (PASS = 0 collisions)\n\n");
    md.push_str(&format!("| Algorithm | {} |\n", cols.join(" | ")));
    md.push_str(&format!("|---|{}|\n", cols.iter().map(|_| "---:").collect::<Vec<_>>().join("|")));
    let mut coll: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in &sorted {
        for c in &r.collisions {
            coll.entry(c.name.clone()).or_default().push(if c.collisions == 0 { "PASS".into() } else { c.collisions.to_string() });
        }
    }
    for (name, cells) in &coll {
        md.push_str(&format!("| {} | {} |\n", name, cells.join(" | ")));
    }
    md
}

pub fn collect_result_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if !dir.exists() { return out; }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() { stack.push(p); }
                else if p.file_name().and_then(|s| s.to_str()) == Some("bench-ci-results.json") { out.push(p); }
            }
        }
    }
    out
}

#[cfg(test)]
mod ci_tests {
    use super::*;
    fn env(rt: &str, node: &str, plat: &str) -> EnvInfo { EnvInfo { runtime: rt.into(), node: node.into(), platform: plat.into() } }
    #[test]
    fn labels() {
        assert_eq!(env_label(&env("bun", "1.0", "linux")), "Ubuntu (Bun)");
        assert_eq!(env_label(&env("node", "22.1.0", "win32")), "Node 22 (Windows)");
        assert_eq!(env_label(&env("deno", "deno-2.0", "darwin")), "Deno 2.0 (macOS)");
    }
    #[test]
    fn consolidate_sorts() {
        let a = CiResult { env: env("node", "22.0", "win32"), benchmarks: vec![BenchEntry { name: "v4".into(), ops_per_sec: 1_000_000, trials: 10 }], collisions: vec![CollisionEntry { name: "v4".into(), n: 100, collisions: 0 }] };
        let b = CiResult { env: env("bun", "1.0", "linux"), benchmarks: vec![BenchEntry { name: "v4".into(), ops_per_sec: 2_000_000, trials: 10 }], collisions: vec![CollisionEntry { name: "v4".into(), n: 100, collisions: 0 }] };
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
    fn collect_missing_dir() {
        assert!(collect_result_files(std::path::Path::new("/no/such/dir/xyz")).is_empty());
    }
}
