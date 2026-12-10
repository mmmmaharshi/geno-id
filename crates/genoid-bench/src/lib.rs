//! GenoID bench harness: repeated trials, sorted collision, Welch t-test,
//! and structured experiments E1-E6.

use genoid::*;

#[derive(Debug, Clone)]
pub struct BenchStats {
    pub n: usize,
    pub trials: usize,
    pub mean: f64,
    pub std: f64,
    pub min: f64,
    pub max: f64,
    pub median: f64,
    pub iqr: f64,
    pub ci95: (f64, f64),
    pub samples: Vec<f64>,
}

fn t_crit95(df: usize) -> f64 {
    const T: [f64; 30] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.16,
        2.145, 2.131, 2.12, 2.11, 2.101, 2.093, 2.086, 2.08, 2.074, 2.069, 2.064, 2.06, 2.056,
        2.052, 2.048, 2.045, 1.96,
    ];
    if df == 0 {
        return 0.0;
    }
    if df >= 30 {
        return 1.96;
    }
    T[df - 1]
}

/// One result line for every subcommand, so runs with different sample counts
/// are still comparable column for column.
pub fn format_stat(name: &str, s: &BenchStats) -> String {
    format!(
        "  {:20} {:>10.0} ops/s mean±{:<7.0} CI[{:.0}-{:.0}]",
        name, s.mean, s.std, s.ci95.0, s.ci95.1
    )
}

fn summarize(samples: Vec<f64>, n: usize) -> BenchStats {
    let trials = samples.len();
    let mean = if trials == 0 {
        f64::NAN
    } else {
        mean_of(&samples)
    };
    let std = var_of(&samples).sqrt();
    let min = samples.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = samples.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let se = if trials > 1 {
        std / (trials as f64).sqrt()
    } else {
        0.0
    };
    let m = t_crit95(trials - 1) * se;
    BenchStats {
        n,
        trials,
        mean,
        std,
        min,
        max,
        median: median_of(&samples),
        iqr: iqr_of(&samples),
        ci95: (mean - m, mean + m),
        samples,
    }
}

pub fn median_of(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    let mut s = xs.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let m = s.len() / 2;
    if s.len() % 2 == 1 {
        s[m]
    } else {
        (s[m - 1] + s[m]) / 2.0
    }
}

pub fn iqr_of(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let mut s = xs.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = s.len() / 2;
    let (lo, hi) = if s.len() % 2 == 1 {
        (&s[..mid], &s[mid + 1..])
    } else {
        (&s[..mid], &s[mid..])
    };
    median_of(hi) - median_of(lo)
}

pub const Q1_REPS: usize = 30;

pub fn bench_repeated_q1(mut f: impl FnMut() -> String, n: usize) -> BenchStats {
    for _ in 0..3 {
        bench_sync(&mut f, n);
    }
    let mut samples = Vec::with_capacity(Q1_REPS);
    for _ in 0..Q1_REPS {
        samples.push(bench_sync(&mut f, n).ops_per_sec);
    }
    summarize(samples, n)
}

pub fn bench_repeated(mut f: impl FnMut() -> String, n: usize, trials: usize) -> BenchStats {
    for _ in 0..3 {
        bench_sync(&mut f, n);
    }
    let mut samples = Vec::with_capacity(trials);
    for _ in 0..trials {
        samples.push(bench_sync(&mut f, n).ops_per_sec);
    }
    summarize(samples, n)
}

// --- significance (Welch + Cohen d), port of significance.ts ---
fn mean_of(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len() as f64
}
fn var_of(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let m = mean_of(xs);
    xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (xs.len() - 1) as f64
}

const LANCZOS: [f64; 9] = [
    0.9999999999998099,
    676.5203681218851,
    -1259.1392167224028,
    771.3234287776531,
    -176.6150291621406,
    12.507343278686905,
    -0.13857109526572012,
    9.984369578019572e-6,
    1.5056327351493116e-7,
];

fn lgamma(x: f64) -> f64 {
    if x < 0.5 {
        return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - lgamma(1.0 - x);
    }
    let y = x - 1.0;
    let mut a = LANCZOS[0];
    let t = y + 7.5;
    for (i, &c) in LANCZOS.iter().enumerate().skip(1) {
        a += c / (y + i as f64);
    }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (y + 0.5) * t.ln() - t + a.ln()
}

fn betacf(x: f64, a: f64, b: f64) -> f64 {
    let mut c = 1.0f64;
    let mut d = 1.0 - (a + b) * x / (a + 1.0);
    if d.abs() < 1e-300 {
        d = 1e-300;
    }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=200 {
        let m2 = (2 * m) as f64;
        let mut aa = (m as f64 * (b - m as f64) * x) / ((a - 1.0 + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < 1e-300 {
            d = 1e-300;
        }
        c = 1.0 + aa / c;
        if c.abs() < 1e-300 {
            c = 1e-300;
        }
        d = 1.0 / d;
        h *= d * c;
        aa = -((a + m as f64) * (a + b + m as f64) * x) / ((a + m2) * (a + 1.0 + m2));
        d = 1.0 + aa * d;
        if d.abs() < 1e-300 {
            d = 1e-300;
        }
        c = 1.0 + aa / c;
        if c.abs() < 1e-300 {
            c = 1e-300;
        }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < 3e-12 {
            break;
        }
    }
    h
}

fn betai(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    (x.ln() * a + (1.0 - x).ln() * b - lgamma(a) - lgamma(b) + lgamma(a + b)).exp() / a
        * betacf(x, a, b)
}

#[derive(Debug, Clone, Copy)]
pub struct WelchResult {
    pub t: f64,
    pub df: f64,
    pub p: f64,
    pub d: f64,
}

pub fn compare_bench(a: &BenchStats, b: &BenchStats) -> WelchResult {
    let (sa, sb) = (&a.samples, &b.samples);
    let (na, nb) = (sa.len() as f64, sb.len() as f64);
    let (ma, mb) = (mean_of(sa), mean_of(sb));
    let (va, vb) = (var_of(sa), var_of(sb));
    if va + vb == 0.0 {
        return WelchResult {
            t: 0.0,
            df: (na + nb - 2.0).max(1.0),
            p: 1.0,
            d: 0.0,
        };
    }
    let se = (va / na + vb / nb).sqrt();
    let t = (ma - mb) / se;
    let df = (va / na + vb / nb).powi(2)
        / ((va / na).powi(2) / (na - 1.0) + (vb / nb).powi(2) / (nb - 1.0));
    let x = df / (df + t * t);
    let p = betai(x, df / 2.0, 0.5);
    let pooled = (((na - 1.0) * va + (nb - 1.0) * vb) / (na + nb - 2.0)).sqrt();
    let d = if pooled == 0.0 {
        0.0
    } else {
        (ma - mb) / pooled
    };
    WelchResult { t, df, p, d }
}

// --- sorted collision (radix), port of collisionTestSorted ---
fn parse_uuid_row(uuid: &str, words: &mut [u32], off: usize) {
    let b = genoid::uuid_to_bytes(uuid).unwrap_or([0u8; 16]);
    for slot in 0..4 {
        let w = u32::from_be_bytes([
            b[slot * 4],
            b[slot * 4 + 1],
            b[slot * 4 + 2],
            b[slot * 4 + 3],
        ]);
        words[off + 3 - slot] = w;
    }
}

fn radix_sort_rows(cur: &mut [u32], aux: &mut [u32], n: usize) {
    let mut counts = vec![0usize; 65536];
    let (mut src_is_cur, mut lo) = (true, 0u32);
    for word in 0..4 {
        for pass in 0..2 {
            let div = if pass == 0 { 1u32 } else { 65536u32 };
            let (src, dst): (&mut [u32], &mut [u32]) =
                if src_is_cur { (cur, aux) } else { (aux, cur) };
            counts.fill(0);
            for i in 0..n {
                counts[((src[i * 4 + word] / div) % 65536) as usize] += 1;
            }
            let mut sum = 0usize;
            for slot in counts.iter_mut() {
                let c = *slot;
                *slot = sum;
                sum += c;
            }
            for i in 0..n {
                let key = ((src[i * 4 + word] / div) % 65536) as usize;
                let p = counts[key] * 4;
                counts[key] += 1;
                dst[p..p + 4].copy_from_slice(&src[i * 4..i * 4 + 4]);
            }
            src_is_cur = !src_is_cur;
            lo += 1;
        }
    }
    let _ = lo;
    if !src_is_cur {
        cur.clone_from_slice(aux);
    }
}

pub fn collision_test_sorted(mut f: impl FnMut() -> String, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let mut words = vec![0u32; n * 4];
    for i in 0..n {
        let s = f();
        parse_uuid_row(&s, &mut words, i * 4);
    }
    let mut aux = vec![0u32; n * 4];
    radix_sort_rows(&mut words, &mut aux, n);
    let mut collisions = 0;
    for k in 1..n {
        let (p, o) = ((k - 1) * 4, k * 4);
        if words[p..p + 4] == words[o..o + 4] {
            collisions += 1;
        }
    }
    collisions
}

// --- E1/E2/E3/E6 structured experiments ---
pub struct E1Result {
    pub fields_checked: usize,
    pub mismatches: usize,
    pub violations: usize,
    pub pass: bool,
}

pub fn e1_composition(n: usize) -> E1Result {
    let layout = dbkey_layout();
    let struct_idx: Vec<usize> = layout
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| f.ftype != FieldType::Random)
        .map(|(i, _)| i)
        .collect();
    let mut fail = 0usize;
    let mut violations = 0usize;
    let mut sel_rng = SeededRng::new(11, 22);
    for _ in 0..n {
        let mut ra = [0u8; 16];
        let mut rb = [0u8; 16];
        getrandom::fill(&mut ra).unwrap();
        getrandom::fill(&mut rb).unwrap();
        for parent in [&mut ra, &mut rb] {
            for f in &layout.fields {
                if f.ftype == FieldType::Fixed {
                    write_field_value(parent, f, f.value.unwrap_or(0));
                }
            }
            let mut entropy = SeededRng::new(0x12345678, 0x9E3779B9);
            repair_constraints_entropy(&layout, parent, &mut entropy);
            force_version_variant(parent);
        }
        let mut sb = [0u8; 4];
        sel_rng.fill(&mut sb);
        let sel = u32::from_le_bytes(sb) as u64 % 65536;
        let child = compose_structured(&layout, &ra, &rb, sel);
        for (fi, f) in layout.fields.iter().enumerate() {
            if f.ftype == FieldType::Random {
                continue;
            }
            let src = if ((sel >> fi) & 1) == 1 { &ra } else { &rb };
            if get_field_value(&child, f) != get_field_value(src, f) {
                fail += 1;
            }
            if let Some(c) = &f.constraint {
                if !allowed_ok(c, read_field_u64(&child, f)) {
                    violations += 1;
                }
            }
        }
    }
    let pass = fail == 0 && violations == 0;
    E1Result {
        fields_checked: n * struct_idx.len(),
        mismatches: fail,
        violations,
        pass,
    }
}

pub struct E2Row {
    pub k: usize,
    pub repairs_per_uuid: f64,
    pub trials_per_uuid: String,
}

pub fn e2_repair_vs_rejection() -> Vec<E2Row> {
    let mut rows = Vec::new();
    for k in 1..=6usize {
        let fields: Vec<V8Field> = (0..k)
            .map(|i| V8Field {
                name: format!("c{}", i),
                start: i * 8,
                length: 8,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![0, 1, 2, 3]),
                    ..Default::default()
                }),
                value: None,
            })
            .collect();
        let layout = complete_layout(&format!("k{}", k), fields);
        let n_ga = 20_000usize;
        let mut total_repairs = 0usize;
        let mut entropy = SeededRng::new(0x9E3779B9, k as u32);
        for _ in 0..n_ga {
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes).unwrap();
            force_version_variant(&mut bytes);
            total_repairs += repair_constraints_entropy(&layout, &mut bytes, &mut entropy);
        }
        let analytic = 64f64.powi(k as i32);
        rows.push(E2Row {
            k,
            repairs_per_uuid: total_repairs as f64 / n_ga as f64,
            trials_per_uuid: format!("64^{} = {:.2e} (analytic)", k, analytic),
        });
    }
    rows
}

pub struct E345Result {
    pub n: usize,
    pub collisions: usize,
    pub bound50: f64,
    pub pass: bool,
}

pub fn e3_collision_uniformity(n_coll: usize) -> E345Result {
    let n = n_coll.min(50_000);
    let layout = dbkey_layout();
    let c = collision_test(|| gen_structured_single(&layout), n);
    let random_bits: usize = layout
        .fields
        .iter()
        .filter(|f| f.ftype == FieldType::Random)
        .map(|f| f.length)
        .sum();
    let bound50 = birthday_bound50(random_bits as f64);
    E345Result {
        n,
        collisions: c,
        bound50,
        pass: c == 0,
    }
}

pub struct E6Result {
    pub v4_ops: f64,
    pub base_ops: f64,
    pub struct_ops: f64,
}

pub fn e6_throughput(n: usize) -> E6Result {
    let v4_ops = bench_sync(gen_v4_native, n).ops_per_sec;
    let mut pool = GenoPool::new(64);
    let base_ops = bench_sync(|| pool.next_id(), n).ops_per_sec;
    let layout = dbkey_layout();
    let struct_ops = bench_sync(|| gen_structured_single(&layout), n.min(20_000)).ops_per_sec;
    E6Result {
        v4_ops,
        base_ops,
        struct_ops,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e1_small_passes() {
        let r = e1_composition(200);
        assert!(
            r.pass,
            "mismatches={} violations={}",
            r.mismatches, r.violations
        );
    }

    #[test]
    fn e2_repairs_bounded_by_k() {
        let rows = e2_repair_vs_rejection();
        assert_eq!(rows.len(), 6);
        for row in &rows {
            assert!(
                row.repairs_per_uuid <= row.k as f64 + 0.5
                    && row.repairs_per_uuid >= row.k as f64 - 0.5,
                "k={} repairs={}",
                row.k,
                row.repairs_per_uuid
            );
        }
    }

    #[test]
    fn sorted_matches_set_small() {
        let mut pool = GenoPool::new(8);
        let a = collision_test(|| pool.next_id(), 500);
        let mut pool2 = GenoPool::new(8);
        let b = collision_test_sorted(|| pool2.next_id(), 500);
        assert_eq!(a, b);
        assert_eq!(a, 0);
    }

    #[test]
    fn welch_identical_is_one() {
        let s = BenchStats {
            n: 100,
            trials: 5,
            mean: 1e6,
            std: 10.0,
            min: 0.0,
            max: 0.0,
            median: 1e6,
            iqr: 0.0,
            ci95: (0.0, 0.0),
            samples: vec![1e6, 1e6 + 5.0, 1e6 - 5.0, 1e6 + 2.0, 1e6 - 2.0],
        };
        let r = compare_bench(&s, &s);
        assert!((r.p - 1.0).abs() < 1e-9);
        assert!(r.t.abs() < 1e-9);
    }

    #[test]
    fn no_collisions_small() {
        // Moved with collision_test from the genoid lib: harness behavior belongs here.
        let mut pool = genoid::GenoPool::new(16);
        assert_eq!(collision_test(|| pool.next_id(), 2000), 0);
    }

    #[test]
    fn repeated_has_ci() {
        let mut pool = GenoPool::new(8);
        let s = bench_repeated(|| pool.next_id(), 1000, 5);
        assert_eq!(s.trials, 5);
        assert!(s.mean > 0.0);
        assert!(s.ci95.0 <= s.mean && s.mean <= s.ci95.1);
        assert!(s.ci95.1 > s.ci95.0, "CI must have positive width");
    }
}

// ---- rejection sweep (bench-rejection.ts parity) ----
#[derive(Debug, Clone)]
pub struct RejectionCell {
    pub k: usize,
    pub allowed_size: usize,
    pub density: f64,
    pub geno_repairs_per_id: f64,
    pub geno_ns_per_id: f64,
    pub rejection_trials_per_id: f64,
    pub rejection_measured: bool,
    pub rejection_ns_per_id: Option<f64>,
    pub speedup: f64,
}

pub fn rejection_sweep(ids: usize) -> Vec<RejectionCell> {
    let ks = [1usize, 2, 3, 4, 6];
    let sizes = [128usize, 64, 32, 16, 8, 4, 2, 1];
    let mut cells = Vec::new();
    for &k in &ks {
        for &m in &sizes {
            let density = m as f64 / 256.0;
            let fields: Vec<genoid::V8Field> = (0..k)
                .map(|i| genoid::V8Field {
                    name: format!("f{}", i),
                    start: i * 8,
                    length: 8,
                    ftype: genoid::FieldType::Shard,
                    constraint: Some(genoid::Constraint {
                        allowed: Some((0..m as u64).collect()),
                        ..Default::default()
                    }),
                    value: None,
                })
                .collect();
            let layout = genoid::complete_layout(&format!("rej_k{}_m{}", k, m), fields);
            // geno repairs
            let mut repairs = 0usize;
            let mut entropy = SeededRng::new(0x9E3779B9, (k as u32) ^ (m as u32));
            let t0 = std::time::Instant::now();
            for _ in 0..ids {
                let mut b = [0u8; 16];
                getrandom::fill(&mut b).unwrap();
                genoid::force_version_variant(&mut b);
                repairs += genoid::repair_constraints_entropy(&layout, &mut b, &mut entropy);
            }
            let geno_ns = t0.elapsed().as_nanos() as f64 / ids as f64;
            let analytic = (256.0 / m as f64).powi(k as i32);
            // measure rejection only if feasible (analytic <= 20000), small sample
            let (trials, ns, measured) = if analytic <= 20_000.0 {
                let allowed: std::collections::HashSet<u8> = (0..m as u8).collect();
                let samples = 500usize.min(ids);
                let mut total = 0usize;
                let t1 = std::time::Instant::now();
                let mut pool = [0u8; 65536];
                let mut pi = pool.len();
                for _ in 0..samples {
                    loop {
                        total += 1;
                        let mut ok = true;
                        for _ in 0..k {
                            if pi >= pool.len() {
                                getrandom::fill(&mut pool).unwrap();
                                pi = 0;
                            }
                            let v = pool[pi];
                            pi += 1;
                            if !allowed.contains(&v) {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            break;
                        }
                        if total > samples * 20000 {
                            break;
                        }
                    }
                }
                let ns2 = t1.elapsed().as_nanos() as f64 / samples as f64;
                (total as f64 / samples as f64, Some(ns2), true)
            } else {
                (analytic, None, false)
            };
            let speedup = trials / geno_repairs_per_id_fallback(repairs, ids);
            cells.push(RejectionCell {
                k,
                allowed_size: m,
                density,
                geno_repairs_per_id: repairs as f64 / ids as f64,
                geno_ns_per_id: geno_ns,
                rejection_trials_per_id: trials,
                rejection_measured: measured,
                rejection_ns_per_id: ns,
                speedup,
            });
        }
    }
    cells
}

fn geno_repairs_per_id_fallback(repairs: usize, ids: usize) -> f64 {
    let r = repairs as f64 / ids as f64;
    if r < 1e-9 {
        1e-9
    } else {
        r
    }
}

pub fn range_clamp_mass(ell: u32, min: i64, max: i64) -> (f64, f64, f64) {
    let space = 2f64.powi(ell as i32);
    let lo = (min.max(0) as f64).min(space - 1.0);
    let hi = (max.min(space as i64 - 1).max(0) as f64).min(space - 1.0);
    let p_min = (lo + 1.0) / space;
    let p_max = (space - hi) / space;
    let pinned = (lo + (space - 1.0 - hi)) / space;
    (p_min, p_max, pinned)
}

// ---- repair grid (bench-repair-grid.ts parity) ----
#[derive(Debug, Clone)]
pub struct GridCell {
    pub ell: u32,
    pub m: u32,
    pub max_dev_pp: f64,
    pub pass: bool,
}

pub fn repair_grid(n: usize, seed: u32) -> Vec<GridCell> {
    let mut st = seed;
    let mut next = || {
        st = st.wrapping_mul(1664525).wrapping_add(1013904223);
        (st >> 16) as f64 / 65536.0
    };
    let mut cells = Vec::new();
    for &ell in &[3u32, 4, 8, 12, 16] {
        let space = 1usize << ell;
        for &m in &[2u32, 3, 4, 5, 8] {
            if m as usize >= space {
                continue;
            }
            let fibres: Vec<f64> = (0..m)
                .map(|i| ((space - 1 - i as usize) / m as usize + 1) as f64 / space as f64)
                .collect();
            let mut counts = vec![0usize; m as usize];
            for _ in 0..n {
                let v = (next() * space as f64).floor() as usize;
                counts[v % m as usize] += 1;
            }
            let mut max_dev: f64 = 0.0;
            for i in 0..m as usize {
                let meas = counts[i] as f64 / n as f64;
                max_dev = max_dev.max((meas - fibres[i]).abs() * 100.0);
            }
            cells.push(GridCell {
                ell,
                m,
                max_dev_pp: max_dev,
                pass: max_dev < 0.5,
            });
        }
    }
    cells
}

#[cfg(test)]
mod rejection_tests {
    use super::*;
    #[test]
    fn rejection_no_nan() {
        let cells = rejection_sweep(200);
        assert!(!cells.is_empty());
        for c in &cells {
            assert!(c.geno_repairs_per_id.is_finite());
            assert!(c.rejection_trials_per_id.is_finite());
            assert!(c.density > 0.0 && c.density <= 1.0);
            assert!(c.speedup.is_finite());
        }
        // spot: k=6,m=4 analytic = 64^6
        let cell = cells
            .iter()
            .find(|c| c.k == 6 && c.allowed_size == 4)
            .unwrap();
        assert!((cell.rejection_trials_per_id - 64f64.powi(6)).abs() < 1.0);
        assert!(!cell.rejection_measured);
    }
    #[test]
    fn grid_passes() {
        let cells = repair_grid(50_000, 0x9E3779B9);
        assert!(!cells.is_empty());
        let fails = cells.iter().filter(|c| !c.pass).count();
        assert!(fails <= 2, "fails={}", fails);
        let (pmin, pmax, pinned) = range_clamp_mass(8, 10, 245);
        // pinned double-counts the overlap: pmin + pmax - pinned == 2/space exactly
        assert!(((pmin + pmax - pinned) - 2.0 / 256.0).abs() < 1e-12);
        assert!(pmin > 0.0 && pmax > 0.0);
    }
}

// ---- scaled collision + histogram (collision-100m / histogram-100m parity) ----
fn uuid_str_to_u128(s: &str) -> u128 {
    u128::from_be_bytes(genoid::uuid_to_bytes(s).unwrap_or([0u8; 16]))
}

pub fn uuid_to_key(u: &str) -> (u64, u64) {
    let v = uuid_str_to_u128(u);
    ((v >> 64) as u64, v as u64)
}

pub struct Uuid128Set {
    cap: usize,
    set: std::collections::HashSet<u128>,
}

impl Uuid128Set {
    pub fn new(n: usize, load: f64) -> Self {
        let mut cap = ((n as f64 / load).ceil() as usize).max(16);
        cap = cap.next_power_of_two();
        Self {
            cap,
            set: std::collections::HashSet::with_capacity(n),
        }
    }
    pub fn capacity(&self) -> usize {
        self.cap
    }
    pub fn table_mb(&self) -> f64 {
        (self.cap * 17) as f64 / (1024.0 * 1024.0)
    }
    /// Returns true if already present.
    pub fn add(&mut self, hi: u64, lo: u64) -> bool {
        let v = ((hi as u128) << 64) | lo as u128;
        !self.set.insert(v)
    }
}

pub struct ScaledResult {
    pub n: usize,
    pub collisions: usize,
    pub ms: f64,
    pub ops_per_sec: f64,
    pub table_mb: f64,
}

pub fn collision_test_scaled(mut gen: impl FnMut() -> String, n: usize) -> ScaledResult {
    let mut set = Uuid128Set::new(n, 0.7);
    let table_mb = set.table_mb();
    let t0 = std::time::Instant::now();
    let mut collisions = 0usize;
    for _ in 0..n {
        let s = gen();
        let (hi, lo) = uuid_to_key(&s);
        if set.add(hi, lo) {
            collisions += 1;
        }
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let ops = n as f64 / (ms / 1000.0);
    ScaledResult {
        n,
        collisions,
        ms,
        ops_per_sec: ops,
        table_mb,
    }
}

pub struct HistoResult {
    pub n: usize,
    pub max_dev: f64,
    pub pass: bool,
}

pub fn histogram_uniformity(n: usize) -> HistoResult {
    // Count low nibble of first random field across N structured IDs; uniform => max dev small.
    use std::collections::HashMap;
    let layout = genoid::dbkey_layout();
    let rand_field = layout
        .fields
        .iter()
        .find(|f| f.ftype == genoid::FieldType::Random)
        .cloned();
    // 4-bit nibble (16 buckets): stable at n=2000 (exp=125, std~9%).
    // 8-bit bytes (256 buckets, exp~8) flake: single-bucket noise exceeds 25%.
    let nibble_bits = 4usize;
    let mut counts: HashMap<u64, usize> = HashMap::new();
    for _ in 0..n {
        let id = genoid::gen_structured_single(&layout);
        let b = genoid::uuid_to_bytes(&id).unwrap();
        let v = if let Some(f) = &rand_field {
            let mut x = 0u64;
            for i in 0..f.length.min(nibble_bits) {
                let pos = f.start + i;
                x = (x << 1) | (((b[pos / 8] >> (7 - (pos % 8))) & 1) as u64);
            }
            x
        } else {
            b[0] as u64
        };
        *counts.entry(v).or_insert(0) += 1;
    }
    let k = counts.len().max(1) as f64;
    let exp = n as f64 / k;
    let mut max_dev: f64 = 0.0;
    for &c in counts.values() {
        max_dev = max_dev.max((c as f64 - exp).abs() / exp);
    }
    HistoResult {
        n,
        max_dev,
        pass: max_dev < 0.5,
    }
}

#[cfg(test)]
mod scaled_tests {
    use super::*;
    #[test]
    fn set_detects_dupes() {
        let mut s = Uuid128Set::new(16, 0.7);
        assert!(!s.add(1, 2));
        assert!(s.add(1, 2));
        assert!(!s.add(1, 3));
        assert!(s.capacity().is_power_of_two());
    }
    #[test]
    fn scaled_no_collisions() {
        let mut pool = genoid::GenoPool::new(8);
        let r = collision_test_scaled(|| pool.next_id(), 2000);
        assert_eq!(r.collisions, 0);
        assert!(r.table_mb > 0.0);
    }
    #[test]
    fn histo_uniform() {
        let r = histogram_uniformity(2000);
        assert!(r.pass, "max_dev={}", r.max_dev);
    }
}

// ---- concurrent generation (bench-concurrent.ts parity) ----
pub fn concurrent_layout() -> genoid::V8Layout {
    genoid::complete_layout(
        "concurrent-dbkey",
        vec![
            genoid::V8Field {
                name: "shard".into(),
                start: 0,
                length: 8,
                ftype: genoid::FieldType::Shard,
                constraint: None,
                value: None,
            },
            genoid::V8Field {
                name: "tenant".into(),
                start: 8,
                length: 3,
                ftype: genoid::FieldType::Random,
                constraint: Some(genoid::Constraint {
                    allowed: Some((0..8).collect()),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

#[derive(Debug, Clone)]
pub struct ConcurrentResult {
    pub mode: String,
    pub workers: usize,
    pub per_worker: usize,
    pub total: usize,
    pub collisions: usize,
    pub violations: usize,
}

pub fn bench_concurrent(mode: &str, workers: usize, per_worker: usize) -> ConcurrentResult {
    // Fan out with the canonical shared pool: order-preserving, one slot per worker.
    let idx: Vec<usize> = (0..workers).collect();
    // Owned captures so the worker closure satisfies the HRTB Fn bound.
    let parts: Vec<(Vec<String>, usize)> = genoid_shared::map_pool(
        &idx,
        {
            let mode = mode.to_string();
            move |_, _| {
                let mut ids = Vec::with_capacity(per_worker);
                let mut viol = 0usize;
                if mode == "genoid-structured" {
                    let layout = concurrent_layout();
                    for _ in 0..per_worker {
                        let u = genoid::gen_structured_single(&layout);
                        let b = genoid::uuid_to_bytes(&u).unwrap();
                        if b[6] >> 4 != 0x8 || b[8] >> 6 != 0b10 {
                            viol += 1;
                        } else {
                            let m = genoid::read_structured_map(&u, &layout).unwrap();
                            if let Some(t) = m.get("tenant") {
                                if *t > 7 {
                                    viol += 1;
                                }
                            }
                        }
                        ids.push(u);
                    }
                } else {
                    let mut pool = genoid::GenoPool::new(16);
                    for _ in 0..per_worker {
                        let u = pool.next_id();
                        let b = genoid::uuid_to_bytes(&u).unwrap();
                        if b[6] >> 4 != 0x8 || b[8] >> 6 != 0b10 {
                            viol += 1;
                        }
                        ids.push(u);
                    }
                }
                (ids, viol)
            }
        },
        workers.max(1),
    );
    let mut all = Vec::new();
    let mut violations = 0usize;
    for (ids, v) in parts {
        violations += v;
        all.extend(ids);
    }
    let total = all.len();
    let unique: std::collections::HashSet<_> = all.into_iter().collect();
    let collisions = total - unique.len();
    ConcurrentResult {
        mode: mode.into(),
        workers,
        per_worker,
        total,
        collisions,
        violations,
    }
}

#[cfg(test)]
mod concurrent_tests {
    use super::*;
    #[test]
    fn concurrent_no_collisions() {
        for mode in ["genoid", "genoid-structured"] {
            let r = bench_concurrent(mode, 4, 200);
            assert_eq!(r.collisions, 0, "mode={}", mode);
            assert_eq!(r.violations, 0, "mode={}", mode);
            assert_eq!(r.total, 800);
        }
    }
}

// ---- full bench.ts parity: format validation + uniformity ----
pub fn validate_format(uuid: &str, expected_version: char) -> bool {
    if uuid.len() != 36 {
        return false;
    }
    let b = uuid.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        let dash = matches!(i, 8 | 13 | 18 | 23);
        if dash {
            if c != b'-' {
                return false;
            }
        } else if !c.is_ascii_hexdigit() {
            return false;
        }
    }
    if b[14] as char != expected_version {
        return false;
    }
    matches!(b[19] as char, '8' | '9' | 'a' | 'b')
}

pub struct Uniformity {
    pub bit_balance: f64,
    pub chi_sq: f64,
    pub pass: bool,
}

pub fn uniformity_test(ids: &[String]) -> Uniformity {
    let mut ones = 0u64;
    let mut total = 0u64;
    let mut hist = [0u64; 256];
    for (i, id) in ids.iter().enumerate() {
        if let Ok(b) = genoid::uuid_to_bytes(id) {
            if i < 20_000 {
                hist[b[0] as usize] += 1;
            }
            for &byte in &b {
                for bit in 0..8 {
                    if (byte >> bit) & 1 == 1 {
                        ones += 1;
                    }
                    total += 1;
                }
            }
        }
    }
    let n = ids.len().max(1) as f64;
    let expected = n.min(20_000.0) / 256.0;
    let mut chi = 0.0;
    for &o in &hist {
        chi += (o as f64 - expected).powi(2) / expected.max(1e-9);
    }
    let balance = ones as f64 / total.max(1) as f64;
    Uniformity {
        bit_balance: balance,
        chi_sq: chi,
        pass: chi < 293.25 && (balance - 0.5).abs() < 0.02,
    }
}

#[cfg(test)]
mod full_tests {
    use super::*;
    #[test]
    fn format_all_valid() {
        assert!(validate_format(&genoid::gen_v4_native(), '4'));
        assert!(validate_format(&genoid::gen_v7(), '7'));
        assert!(validate_format(&genoid::gen_math_random(), '4'));
        assert!(validate_format(&genoid::gen_hash_uuid(), '5'));
        let mut pool = genoid::GenoPool::new(8);
        assert!(validate_format(&pool.next_id(), '8'));
        assert!(validate_format(
            &genoid::gen_structured_single(&genoid::dbkey_layout()),
            '8'
        ));
        assert!(!validate_format("not-a-uuid", '4'));
        let mut bad = genoid::gen_v4_native();
        bad.replace_range(14..15, "8");
        assert!(!validate_format(&bad, '4'));
    }
    #[test]
    fn uniformity_passes() {
        // Deterministic seeded IDs (stable; OS randomness flakes chi-sq at alpha=0.05).
        let mut rng = genoid::SeededRng::new(1234, 5678);
        let mk = |rng: &mut genoid::SeededRng| {
            let mut b = [0u8; 16];
            rng.fill(&mut b);
            b[6] = (b[6] & 0x0F) | 0x40;
            b[8] = (b[8] & 0x3F) | 0x80;
            genoid::to_uuid_string(&b)
        };
        let ids: Vec<String> = (0..2000).map(|_| mk(&mut rng)).collect();
        let u = uniformity_test(&ids);
        assert!(u.pass, "balance={} chi={}", u.bit_balance, u.chi_sq);
        let ids2: Vec<String> = (0..2000).map(|_| mk(&mut rng)).collect();
        let u2 = uniformity_test(&ids2);
        assert!(u2.pass, "balance={} chi={}", u2.bit_balance, u2.chi_sq);
    }
}

// ---- bench-core (moved from genoid lib: harness belongs with the bench crate) ----
pub struct BenchResult {
    pub n: usize,
    pub elapsed_secs: f64,
    pub ops_per_sec: f64,
}

pub fn bench_sync(mut f: impl FnMut() -> String, n: usize) -> BenchResult {
    use std::time::Instant;
    if n == 0 {
        return BenchResult {
            n,
            elapsed_secs: 0.0,
            ops_per_sec: 0.0,
        };
    }
    let mut sink: usize = 0;
    let start = Instant::now();
    for _ in 0..n {
        sink += f().bytes().next().unwrap_or(0) as usize;
    }
    let e = start.elapsed().as_secs_f64();
    if sink == usize::MAX {
        panic!("unreachable");
    }
    BenchResult {
        n,
        elapsed_secs: e,
        ops_per_sec: n as f64 / e,
    }
}

pub fn birthday_bound50(entropy_bits: f64) -> f64 {
    if entropy_bits <= 0.0 {
        return 0.0;
    }
    1.1774 * (2f64.powf(entropy_bits)).sqrt()
}

pub fn collision_test(mut f: impl FnMut() -> String, n: usize) -> usize {
    use std::collections::HashSet;
    let mut set = HashSet::with_capacity(n.min(100_000));
    let mut collisions = 0;
    for _ in 0..n {
        let v = f();
        if !set.insert(v) {
            collisions += 1;
        }
    }
    collisions
}

#[cfg(test)]
mod q1_throughput_tests {
    use super::*;
    #[test]
    fn median_iqr_known() {
        let xs = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert!((median_of(&xs) - 3.0).abs() < 1e-9);
        assert!((iqr_of(&xs) - 3.0).abs() < 1e-9);
    }
    #[test]
    fn q1_uses_30_reps_with_median_iqr() {
        let mut pool = genoid::GenoPool::new(8);
        let s = bench_repeated_q1(|| pool.next_id(), 500);
        assert_eq!(s.trials, 30);
        assert!(s.median >= s.min && s.median <= s.max);
        assert!(s.iqr >= 0.0);
    }
}
/// One row of results/rejection-sweep.json. Keys come from the fields, so a
/// renamed field cannot drift from the published JSON.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectionRow {
    pub k: usize,
    pub allowed_size: usize,
    pub density: f64,
    pub geno_repairs_per_id: f64,
    pub geno_ns_per_id: f64,
    pub rejection_trials_per_id: f64,
    #[serde(rename = "rejectionTrialsMeasured")]
    pub rejection_measured: bool,
    #[serde(rename = "speedupVsGeno")]
    pub speedup: f64,
}

impl From<&crate::RejectionCell> for RejectionRow {
    fn from(c: &crate::RejectionCell) -> Self {
        Self {
            k: c.k,
            allowed_size: c.allowed_size,
            density: c.density,
            geno_repairs_per_id: c.geno_repairs_per_id,
            geno_ns_per_id: c.geno_ns_per_id,
            rejection_trials_per_id: c.rejection_trials_per_id,
            rejection_measured: c.rejection_measured,
            speedup: c.speedup,
        }
    }
}

/// One throughput arm in results/showdown.json.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowdownArm {
    pub name: String,
    pub ops_per_sec: f64,
    pub ci95: (f64, f64),
    pub trials: usize,
}

/// Conformance check row in results/showdown.json.
#[derive(serde::Serialize)]
pub struct ShowdownCheck {
    pub name: String,
    pub observed: String,
    pub pass: bool,
}

/// The whole showdown document; field order is the published key order.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowdownDoc {
    pub throughput: Vec<ShowdownArm>,
    pub uniformity: ShowdownUniformity,
    pub monotonic: ShowdownMonotonic,
    pub violations: usize,
    pub collisions: usize,
    pub checks: Vec<ShowdownCheck>,
}

/// Uniformity block of the showdown document.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowdownUniformity {
    pub allowed_chi2_df4: f64,
    pub range_chi2_df9: f64,
    pub draws: u32,
}

/// Monotonicity block of the showdown document.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowdownMonotonic {
    pub inversions: usize,
    pub tick_bumps: usize,
    pub resets: usize,
    pub clock_regression_pass: bool,
}
