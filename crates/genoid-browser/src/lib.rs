//! Browser report port (src/benchmark.ts + index.html).
//! Static HTML renderer with the same 6 ALGOS, tables, and native callout.
//! Replaces live DOM (queryButton/queryDiv/init/runAll) with a headless
//! report: run benches in Rust, embed rows into the same table structure.

#[derive(Debug, Clone)]
pub struct AlgoMeta {
    pub key: &'static str,
    pub name: &'static str,
    pub entropy: u32,
    pub source: &'static str,
    pub sec: &'static str,
}

pub const ALGOS: [AlgoMeta; 6] = [
    AlgoMeta { key: "v4", name: "crypto.randomUUID (v4)", entropy: 122, source: "OS CSPRNG", sec: "High" },
    AlgoMeta { key: "v7", name: "UUIDv7 (custom, RFC 9562)", entropy: 74, source: "OS CSPRNG", sec: "High* (timestamp leaks creation time)" },
    AlgoMeta { key: "hash", name: "SHA-256 hash-derived (v5-style)", entropy: 121, source: "OS CSPRNG + SHA-256", sec: "High (slower)" },
    AlgoMeta { key: "mr", name: "Math.random (v4-format)", entropy: 122, source: "Xorshift128+ PRNG", sec: "Insecure (state-recoverable)" },
    AlgoMeta { key: "geno", name: "GenoID (proposed, v8)", entropy: 122, source: "Pooled OS CSPRNG (refills every 256 UUIDs) + byte-level crossover/mutation", sec: "High (near-native speed)" },
    AlgoMeta { key: "geno-struct", name: "GenoID-structured (dbkey, v8)", entropy: 50, source: "Pooled CSPRNG + declared v8 layout (timestamp/shard/monotonic-counter) + field-boundary crossover + constraint repair", sec: "High (composition framework)" },
];

#[derive(Debug, Clone)]
pub struct SpeedRow {
    pub key: String,
    pub mean: f64,
    pub std: f64,
    pub ci_lo: f64,
    pub ci_hi: f64,
}
#[derive(Debug, Clone)]
pub struct CollRow {
    pub key: String,
    pub n: usize,
    pub collisions: usize,
    pub bound50: f64,
}

pub fn render_report(
    speed: &[SpeedRow],
    colls: &[CollRow],
    plan: &str,
    native_note: &str,
    samples: &[(String, String)],
) -> String {
    let mut s = String::new();
    s.push_str("<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"UTF-8\" /><title>Browser UUID Generation: Algorithm Comparison Benchmark</title></head>\n<body>\n");
    s.push_str("<h1>Browser UUID Generation: Cross-Algorithm Benchmark</h1>\n");
    s.push_str("<h2>1. Live sample output</h2>\n<div id=\"samples\">");
    for (name, v) in samples {
        s.push_str(&format!("<div><b>{}:</b> <code>{}</code></div>", name, v));
    }
    s.push_str("</div>\n<h2>2. Benchmark controls</h2>\n");
    s.push_str(&format!(
        "<div id=\"planLabel\">Generation plan: {}</div>\n<pre id=\"log\"></pre>\n",
        plan
    ));
    s.push_str("<h2>3. Results</h2>\n<table id=\"resultsTable\" border=\"1\" cellpadding=\"6\">\n<thead><tr><th>Algorithm</th><th>Ops/sec</th><th>Mean time/op</th><th>95% CI</th><th>Random entropy (bits)</th><th>RNG source</th><th>Security class</th></tr></thead>\n<tbody>");
    for row in speed {
        let meta = ALGOS.iter().find(|a| a.key == row.key).unwrap();
        s.push_str(&format!("\n<tr><td>{}</td><td>{:.0} ± {:.0}</td><td>{:.3} µs</td><td>{:.0}–{:.0}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            meta.name, row.mean, row.std, 1e6 / row.mean.max(1.0), row.ci_lo, row.ci_hi, meta.entropy, meta.source, meta.sec));
    }
    s.push_str("\n</tbody></table>\n<h2>4. Collision test (empirical) &amp; theoretical bound</h2>\n<table id=\"collTable\" border=\"1\" cellpadding=\"6\">\n<thead><tr><th>Algorithm</th><th>Sample size</th><th>Collisions found</th><th>n for 50% collision prob. (theoretical)</th></tr></thead>\n<tbody>");
    for c in colls {
        let meta = ALGOS.iter().find(|a| a.key == c.key).unwrap();
        s.push_str(&format!(
            "\n<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.3e}</td></tr>",
            meta.name, c.n, c.collisions, c.bound50
        ));
    }
    s.push_str("\n</tbody></table>\n<h2>5. Native baseline throughput note</h2>\n");
    s.push_str(&format!("<div id=\"nativeCallout\">{}</div>\n<button id=\"runBtn\">Run full benchmark</button>\n</body></html>", native_note));
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn algos_match_ts() {
        assert_eq!(ALGOS.len(), 6);
        assert_eq!(ALGOS[0].entropy, 122);
        assert_eq!(ALGOS[1].entropy, 74);
        assert_eq!(ALGOS[5].key, "geno-struct");
    }
    #[test]
    fn report_has_tables() {
        let speed: Vec<SpeedRow> = ALGOS
            .iter()
            .map(|a| SpeedRow {
                key: a.key.into(),
                mean: 1e6,
                std: 1e4,
                ci_lo: 9e5,
                ci_hi: 1.1e6,
            })
            .collect();
        let colls: Vec<CollRow> = ALGOS
            .iter()
            .map(|a| CollRow {
                key: a.key.into(),
                n: 1000,
                collisions: 0,
                bound50: 1e18,
            })
            .collect();
        let html = render_report(&speed, &colls, "compiled-direct-v8", "native v4 slow", &[]);
        for id in [
            "samples",
            "planLabel",
            "log",
            "resultsTable",
            "collTable",
            "nativeCallout",
            "runBtn",
        ] {
            assert!(html.contains(id), "missing {}", id);
        }
        for a in ALGOS {
            assert!(html.contains(a.name), "missing {}", a.name);
        }
    }
    #[test]
    fn native_callout_present() {
        let html = render_report(
            &[],
            &[],
            "single-parent-pooled",
            "GenoID pool 2x faster than native v4",
            &[(
                "GenoID".into(),
                "8xxxxxxx-xxxx-8xxx-xxxx-xxxxxxxxxxxx".into(),
            )],
        );
        assert!(html.contains("GenoID pool"));
        assert!(html.contains("Generation plan: single-parent-pooled"));
    }
}
