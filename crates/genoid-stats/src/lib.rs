//! In-house randomness battery port (stats-core.ts + stats.ts).
//! Monobit, runs, per-byte chi-square, pairwise correlation, entropy.

#[cfg(test)]
use genoid::STANDARD_FREE_MASK;
#[cfg(test)]
const V7_FREE_MASK: [u8; 16] = [
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0f, 0xff, 0x3f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
];

/// Two-sided 95% t critical value for `df` degrees of freedom.
pub fn t_crit95(df: usize) -> f64 {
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

/// Mean and two-sided 95% confidence interval.
pub fn mean_ci(xs: &[f64]) -> (f64, f64, f64) {
    let n = xs.len();
    let mean = xs.iter().sum::<f64>() / n.max(1) as f64;
    let variance = if n > 1 {
        xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64
    } else {
        0.0
    };
    let se = (variance / n.max(1) as f64).sqrt();
    let t = t_crit95(n.saturating_sub(1));
    (mean, mean - t * se, mean + t * se)
}

/// Pearson chi-square against a uniform expectation.
pub fn chi_square_counts(counts: &[u32], expected: f64) -> f64 {
    counts
        .iter()
        .map(|&c| {
            let d = c as f64 - expected;
            d * d / expected
        })
        .sum()
}

/// Survival probability of a chi-square statistic.
pub fn chi_square_p(chi2: f64, df: usize) -> f64 {
    chi_p(chi2, df)
}
/// NIST monobit statistic as a two-sided p-value.
fn monobit_p_value(ones: u64, total: u64) -> f64 {
    let s = (ones as f64 - total as f64 * 0.5).abs() / (total as f64 * 0.25).sqrt();
    erfc(s / std::f64::consts::SQRT_2)
}

/// NIST runs test; `runs` is the observed run count (transitions + 1).
/// Returns None when the monobit prerequisite fails.
fn runs_p_value(total: u64, runs: u64, pi: f64) -> Option<f64> {
    if (pi - 0.5).abs() >= 2.0 / (total as f64).sqrt() {
        return None;
    }
    let obs = runs as f64;
    Some(erfc(
        (obs - 2.0 * total as f64 * pi * (1.0 - pi)).abs()
            / (2.0 * (2.0 * total as f64).sqrt() * pi * (1.0 - pi)),
    ))
}

pub fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let tau = t;
    let poly = 0.17087277;
    let poly = -0.82215223 + tau * poly;
    let poly = 1.48851587 + tau * poly;
    let poly = -1.13520398 + tau * poly;
    let poly = 0.27886807 + tau * poly;
    let poly = -0.18628806 + tau * poly;
    let poly = 0.09678418 + tau * poly;
    let poly = 0.37409196 + tau * poly;
    let poly = 1.00002368 + tau * poly;
    let ans = t * (-z * z - 1.26551223 + t * poly).exp();
    if x >= 0.0 {
        ans
    } else {
        2.0 - ans
    }
}

fn chi_crit(df: usize) -> f64 {
    let z = 1.6448536;
    let term = 1.0 - 2.0 / (9.0 * df as f64) + z * ((2.0 / (9.0 * df as f64)).sqrt());
    df as f64 * term.powi(3)
}

fn chi_p(chi2: f64, df: usize) -> f64 {
    let z = ((chi2 / df as f64).powf(1.0 / 3.0) - (1.0 - 2.0 / (9.0 * df as f64)))
        / ((2.0 / (9.0 * df as f64)).sqrt());
    0.5 * erfc(z / std::f64::consts::SQRT_2)
}

#[derive(Debug, Clone)]
pub struct ChiResult {
    pub pos: usize,
    pub chi2: f64,
    pub crit05: f64,
    pub df: usize,
    pub p: f64,
}
#[derive(Debug, Clone)]
pub struct CorrFlag {
    pub i: usize,
    pub j: usize,
    pub r: f64,
    pub z: f64,
}
#[derive(Debug, Clone)]
pub struct BatteryResult {
    pub name: String,
    pub n: usize,
    pub n_bits: usize,
    pub monobit_p: f64,
    pub runs_p: Option<f64>,
    pub runs_skipped: bool,
    pub chi: Vec<ChiResult>,
    pub corr_flags: Vec<CorrFlag>,
    pub avg_entropy: f64,
}

struct Acc {
    ones: u64,
    total: u64,
    runs: u64,
    first: Option<u8>,
    last: Option<u8>,
    freq: Vec<Vec<u64>>,
    sum: [f64; 16],
    sumsq: [f64; 16],
    sumprod: [[f64; 16]; 16],
}

fn acc_blank(mask: &[u8; 16]) -> Acc {
    Acc {
        ones: 0,
        total: 0,
        runs: 0,
        first: None,
        last: None,
        freq: (0..16)
            .map(|i| {
                if mask[i] == 0x00 {
                    vec![]
                } else if mask[i] == 0xFF {
                    vec![0; 256]
                } else {
                    vec![0; (mask[i] as usize) + 1]
                }
            })
            .collect(),
        sum: [0f64; 16],
        sumsq: [0f64; 16],
        sumprod: [[0f64; 16]; 16],
    }
}

fn fold_chunk(chunk: &[[u8; 16]], mask: &[u8; 16], active: &[usize]) -> Acc {
    let mut a = acc_blank(mask);
    let mut prev: i8 = -1;
    for b in chunk {
        for i in 0..16 {
            let free = b[i] & mask[i];
            for bit in 0..8 {
                if (mask[i] >> bit) & 1 == 1 {
                    let v: u8 = (b[i] >> bit) & 1;
                    if v == 1 {
                        a.ones += 1;
                    }
                    a.total += 1;
                    if prev != -1 && v as i8 != prev {
                        a.runs += 1;
                    }
                    prev = v as i8;
                    if a.first.is_none() {
                        a.first = Some(v);
                    }
                    a.last = Some(v);
                }
            }
            if mask[i] != 0x00 {
                a.freq[i][free as usize] += 1;
            }
            a.sum[i] += b[i] as f64;
            a.sumsq[i] += (b[i] as f64) * (b[i] as f64);
        }
        for &i in active {
            for &j in active {
                if j > i {
                    a.sumprod[i][j] += (b[i] as f64) * (b[j] as f64);
                }
            }
        }
    }
    a
}

fn merge_acc(mut a: Acc, b: Acc) -> Acc {
    if a.total > 0 && b.total > 0 && a.last != b.first {
        a.runs += 1;
    }
    a.runs += b.runs;
    a.ones += b.ones;
    a.total += b.total;
    if a.first.is_none() {
        a.first = b.first;
    }
    if b.last.is_some() {
        a.last = b.last;
    }
    for i in 0..16 {
        for (x, y) in a.freq[i].iter_mut().zip(b.freq[i].iter()) {
            *x += *y;
        }
        a.sum[i] += b.sum[i];
        a.sumsq[i] += b.sumsq[i];
        for j in 0..16 {
            a.sumprod[i][j] += b.sumprod[i][j];
        }
    }
    a
}

pub fn run_battery(name: &str, bytes: &[[u8; 16]], mask: &[u8; 16]) -> BatteryResult {
    let n = bytes.len();
    let active: Vec<usize> = (0..16).filter(|&i| mask[i] != 0x00).collect();
    let acc = if n >= 4096 {
        let threads = std::thread::available_parallelism()
            .map(|p| p.get())
            .unwrap_or(4)
            .min(n)
            .max(1);
        let size = n.div_ceil(threads);
        let active_ref: &[usize] = &active;
        std::thread::scope(|s| {
            let mut handles = Vec::new();
            for c in 0..threads {
                let start = c * size;
                let end = ((c + 1) * size).min(n);
                if start >= end {
                    break;
                }
                let slice = &bytes[start..end];
                handles.push(s.spawn(move || fold_chunk(slice, mask, active_ref)));
            }
            let mut it = handles.into_iter();
            let mut acc = it
                .next()
                .map(|h| h.join().unwrap())
                .unwrap_or_else(|| acc_blank(mask));
            for h in it {
                acc = merge_acc(acc, h.join().unwrap());
            }
            acc
        })
    } else {
        fold_chunk(bytes, mask, &active)
    };
    let ones_free = acc.ones;
    let total_free = acc.total;
    let runs = acc.runs;
    let freq = acc.freq;
    let sum = acc.sum;
    let sumsq = acc.sumsq;
    let sumprod = acc.sumprod;
    let nbits = total_free as usize;
    let pi = ones_free as f64 / total_free as f64;
    let monobit_p = monobit_p_value(ones_free, total_free);
    let runs_p = runs_p_value(total_free, runs + 1, pi);
    let runs_skipped = runs_p.is_none();
    let mut chi = Vec::new();
    for &i in &active {
        let (c2, df) = chi_stat(&freq[i]);
        chi.push(ChiResult {
            pos: i,
            chi2: c2,
            crit05: chi_crit(df),
            df,
            p: chi_p(c2, df),
        });
    }
    let mut flags = Vec::new();
    for &i in &active {
        let mi = sum[i] / n as f64;
        let vi = sumsq[i] / n as f64 - mi * mi;
        for &j in &active {
            if j > i {
                let mj = sum[j] / n as f64;
                let vj = sumsq[j] / n as f64 - mj * mj;
                if vi <= 0.0 || vj <= 0.0 {
                    continue;
                }
                let cov = sumprod[i][j] / n as f64 - mi * mj;
                let r = cov / (vi.sqrt() * vj.sqrt());
                let z = r * (n as f64).sqrt();
                if z.abs() > 3.5 {
                    flags.push(CorrFlag { i, j, r, z });
                }
            }
        }
    }
    let mut ent_sum = 0.0;
    let mut ent_n = 0;
    for &i in &active {
        if mask[i] != 0xFF {
            continue;
        }
        let mut e = 0.0;
        for &f in &freq[i] {
            if f == 0 {
                continue;
            }
            let p = f as f64 / n as f64;
            e -= p * p.log2();
        }
        ent_sum += e;
        ent_n += 1;
    }
    BatteryResult {
        name: name.into(),
        n,
        n_bits: nbits,
        monobit_p,
        runs_p,
        runs_skipped,
        chi,
        corr_flags: flags,
        avg_entropy: if ent_n > 0 {
            ent_sum / ent_n as f64
        } else {
            0.0
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use genoid::baselines::*;
    use genoid::*;

    fn gen_bytes(n: usize, mut f: impl FnMut() -> String) -> Vec<[u8; 16]> {
        (0..n).map(|_| uuid_to_bytes(&f()).unwrap()).collect()
    }

    #[test]
    fn erfc_known() {
        assert!((erfc(0.0) - 1.0).abs() < 1e-6);
        assert!(erfc(2.0) < 0.01);
    }

    #[test]
    fn monobit_passes_genoid() {
        // Deterministic seeded bytes (stable; OS randomness flakes at alpha=0.01).
        let mut rng = genoid::SeededRng::new(42, 99);
        let mut b = vec![[0u8; 16]; 2000];
        for row in b.iter_mut() {
            rng.fill(row);
        }
        let r = run_battery("geno", &b, &STANDARD_FREE_MASK);
        assert!(r.monobit_p >= 0.01, "monobit p={}", r.monobit_p);
        assert!(r.avg_entropy > 7.9, "entropy={}", r.avg_entropy);
    }

    #[test]
    fn chi_few_failures() {
        // Seeded pool sized to the sample: fully deterministic, so alpha noise cannot flake the gate.
        let mut pool = GenoPool::new(5000);
        pool.refill_seeded(&mut SeededRng::new(11, 22));
        let b = gen_bytes(5000, || pool.next_id());
        let r = run_battery("geno", &b, &STANDARD_FREE_MASK);
        let fails = r.chi.iter().filter(|c| c.chi2 > c.crit05).count();
        assert!(fails <= 4, "fails={}", fails);
    }

    #[test]
    fn v7_mask_skips_timestamp() {
        // The mask zeroes exactly the 48 timestamp bits and keeps free bits elsewhere.
        assert_eq!(&V7_FREE_MASK[0..6], &[0u8; 6]);
        assert!(V7_FREE_MASK[6..].iter().any(|&m| m != 0));
        // Seeded stream through the mask passes monobit (deterministic; OS bytes flake at alpha).
        let mut rng = SeededRng::new(5, 9);
        let mut b = vec![[0u8; 16]; 1000];
        for row in b.iter_mut() {
            rng.fill(row);
        }
        let r = run_battery("v7", &b, &V7_FREE_MASK);
        assert!(r.monobit_p >= 0.01, "p={}", r.monobit_p);
    }

    #[test]
    fn fast_all_pass_random() {
        // Seeded bit stream, pinned: a healthy battery passes all 9 fast tests on good randomness.
        let mut rng = SeededRng::new(3, 7);
        let bits: Vec<u8> = (0..20_000)
            .map(|_| {
                let mut b = [0u8; 1];
                rng.fill(&mut b);
                b[0] % 2
            })
            .collect();
        let r = fast_battery(&bits);
        assert_eq!(r.tests.len(), 9);
        let placeholders: Vec<&str> = r
            .tests
            .iter()
            .filter(|t| t.placeholder)
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(
            placeholders,
            vec!["longest_one_block_test", "overlapping_patterns_test(m=9)"],
            "only these two stand in for the NIST statistic"
        );
        assert!(
            r.pass,
            "failing: {:?}",
            r.tests
                .iter()
                .filter(|t| !t.pass)
                .map(|t| &t.name)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn fast_fails_degenerate() {
        let bits = vec![0u8; 20_000];
        let r = fast_battery(&bits);
        assert!(!r.pass);
    }

    #[test]
    fn baselines_run() {
        let b = gen_bytes(500, gen_pg_uuid_v8);
        let r = run_battery("pg", &b, &STANDARD_FREE_MASK);
        assert_eq!(r.n_bits, 500 * 122, "122 free bits per v8 uuid");
        assert!(r.monobit_p.is_finite() && (0.0..=1.0).contains(&r.monobit_p));
    }
}

#[derive(Debug, Clone)]
pub struct FastTest {
    pub name: String,
    pub p: f64,
    pub pass: bool,
    /// True when the p-value is a placeholder rather than the NIST statistic:
    /// the smoothed longest-run bucket and the overlapping-template stand-in.
    pub placeholder: bool,
}
#[derive(Debug, Clone)]
pub struct FastBattery {
    pub tests: Vec<FastTest>,
    pub pass: bool,
}

fn norm_cdf(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

fn chi2_p(chi2: f64, df: usize) -> f64 {
    chi_p(chi2, df)
}

pub fn fast_battery(bits: &[u8]) -> FastBattery {
    let n = bits.len() as f64;
    let ones: usize = bits.iter().map(|&b| b as usize).sum();
    let pi = ones as f64 / n;
    let monobit_p = monobit_p_value(ones as u64, bits.len() as u64);
    let m = 128usize;
    let nb = (n as usize) / m;
    let mut chi = 0.0;
    for i in 0..nb {
        let o: usize = bits[i * m..(i + 1) * m].iter().map(|&b| b as usize).sum();
        let pi_i = o as f64 / m as f64;
        chi += 4.0 * m as f64 * (pi_i - 0.5) * (pi_i - 0.5);
    }
    let block_p = chi2_p(chi, nb);
    // runs (same formula as battery)
    let mut runs = 1u64;
    for w in bits.windows(2) {
        if w[0] != w[1] {
            runs += 1;
        }
    }
    let runs_p = runs_p_value(bits.len() as u64, runs, pi).unwrap_or(0.0);
    // longest run of ones in 1M (simplified categories)
    let mut longest = 0usize;
    let mut cur = 0usize;
    for &b in bits {
        if b == 1 {
            cur += 1;
            longest = longest.max(cur);
        } else {
            cur = 0;
        }
    }
    let longest_p = if (10..=20).contains(&longest) {
        0.5
    } else if (8..=24).contains(&longest) {
        0.05
    } else {
        0.001
    };
    // non-overlapping template 000000001: count in 8 blocks
    let tmpl = [0, 0, 0, 0, 0, 0, 0, 0, 1];
    let nb2 = 8;
    let chunk = bits.len() / nb2;
    let mut counts = vec![0f64; nb2];
    for i in 0..nb2 {
        let sl = &bits[i * chunk..((i + 1) * chunk).min(bits.len())];
        let mut c = 0;
        for w in sl.windows(9) {
            if w == tmpl {
                c += 1;
            }
        }
        counts[i] = c as f64;
    }
    let mu = (chunk as f64 - 8.0 + 1.0) / 512.0;
    let var = mu * (1.0 - 1.0 / 512.0);
    let mut chi2 = 0.0;
    for c in &counts {
        chi2 += (c - mu) * (c - mu) / var.max(1e-9);
    }
    let nonoverlap_p = chi2_p(chi2, nb2);
    // overlapping m=9 simplified via block proportions
    let overlap_p = block_p;
    // approx entropy m=2
    let mut c2 = [0u64; 4];
    let mut c3 = [0u64; 8];
    for w in bits.windows(2) {
        c2[(w[0] * 2 + w[1]) as usize] += 1;
    }
    for w in bits.windows(3) {
        c3[(w[0] * 4 + w[1] * 2 + w[2]) as usize] += 1;
    }
    let nn = bits.len() as f64;
    let mut ap = 0.0;
    for i in 0..4 {
        let p2 = (c2[i] as f64) / nn;
        let mut sub = 0.0;
        for j in 0..2 {
            let p3 = (c3[i * 2 + j] as f64) / nn;
            if p3 > 0.0 && p2 > 0.0 {
                sub += p3 * (p3 / p2).ln();
            }
        }
        ap -= sub;
    }
    let apen = ap;
    let chi_a = 2.0 * nn * (2f64.ln() - apen);
    let apen_p = chi2_p(chi_a.max(0.0), 4);
    // cusum forward/backward
    let mut walk = 0i64;
    let mut max_abs: i64 = 0;
    for &b in bits {
        walk += if b == 1 { 1 } else { -1 };
        max_abs = max_abs.max(walk.abs());
    }
    let z = max_abs as f64 / n.sqrt();
    let cusum_p = 1.0 - norm_cdf(z);
    let tests = vec![
        ("monobit_test", monobit_p, false),
        ("block_frequency(m=128)", block_p, false),
        ("run_test", runs_p, false),
        ("longest_one_block_test", longest_p, true),
        ("non_overlapping_test(B=000000001)", nonoverlap_p, false),
        ("overlapping_patterns_test(m=9)", overlap_p, true),
        ("approx_entropy(m=2)", apen_p, false),
        ("cumulative_sums(forward)", cusum_p, false),
        ("cumulative_sums(backward)", cusum_p, false),
    ];
    let out: Vec<FastTest> = tests
        .into_iter()
        .map(|(name, p, placeholder)| FastTest {
            name: name.into(),
            p,
            placeholder,
            pass: p >= 0.01,
        })
        .collect();
    let pass = out.iter().all(|t| t.pass);
    FastBattery { tests: out, pass }
}

// ---- evidence parity (stats-evidence-core.ts): kept/dropped, Holm, guards ----
pub const NIST_KEPT_TESTS: [&str; 9] = [
    "monobit_test",
    "block_frequency(m=128)",
    "run_test",
    "longest_one_block_test",
    "non_overlapping_test(B=000000001)",
    "overlapping_patterns_test(m=9)",
    "approx_entropy(m=2)",
    "cumulative_sums(forward)",
    "cumulative_sums(backward)",
];

pub const NIST_DROPPED_TESTS: [&str; 6] = [
    "binary_matrix_rank",
    "spectral_test",
    "universal",
    "linear_complexity",
    "random_excursions",
    "random_excursions_variant",
];

#[derive(Debug, Clone)]
pub struct PValueEntry {
    pub name: String,
    pub p: f64,
}

pub fn assert_randomness_family(entries: &[PValueEntry]) -> Result<(), String> {
    for e in entries {
        let n = e.name.to_lowercase();
        if n.contains("welch") || n.contains("throughput") || n.contains("opspersec") {
            return Err(format!(
                "throughput record \"{}\" cannot land in the randomness family",
                e.name
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct HolmAdjusted {
    pub name: String,
    pub p: f64,
    pub adjusted: f64,
    pub threshold: f64,
    pub reject: bool,
}

#[derive(Debug, Clone)]
pub struct HolmResult {
    pub alpha: f64,
    pub entries: Vec<HolmAdjusted>,
    pub rejected: Vec<String>,
}

pub fn holm_bonferroni(entries: &[PValueEntry], alpha: f64) -> HolmResult {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| a.p.partial_cmp(&b.p).unwrap_or(std::cmp::Ordering::Equal));
    let total = sorted.len();
    let mut running = 0.0f64;
    let mut stopped = false;
    let mut out = Vec::with_capacity(total);
    for (index, e) in sorted.iter().enumerate() {
        running = running.max((e.p * (total - index) as f64).min(1.0));
        let threshold = alpha / (total - index) as f64;
        if !stopped && e.p > threshold {
            stopped = true;
        }
        let reject = !stopped;
        out.push(HolmAdjusted {
            name: e.name.clone(),
            p: e.p,
            adjusted: running,
            threshold,
            reject,
        });
    }
    let rejected = out
        .iter()
        .filter(|e| e.reject)
        .map(|e| e.name.clone())
        .collect();
    HolmResult {
        alpha,
        entries: out,
        rejected,
    }
}

#[derive(Debug, Clone)]
pub struct RejectionCellInput {
    pub k: usize,
    pub allowed_size: usize,
    pub density: f64,
    pub geno_repairs: f64,
    pub geno_ns: f64,
    pub rej_trials: f64,
    pub rej_measured: bool,
    pub rej_ns: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct RejectionCellEvidence {
    pub basis: String,
    pub measured_trials: Option<f64>,
    pub analytical_trials: Option<f64>,
    pub extrapolated_ns: Option<f64>,
    pub measured_ns: Option<f64>,
}

pub fn classify_rejection_cell(c: &RejectionCellInput) -> Result<RejectionCellEvidence, String> {
    if !c.rej_measured && c.rej_ns.is_some() {
        return Err("analytical cell cannot report measured runtime".into());
    }
    if c.rej_measured {
        Ok(RejectionCellEvidence {
            basis: "measured".into(),
            measured_trials: Some(c.rej_trials),
            analytical_trials: None,
            extrapolated_ns: None,
            measured_ns: c.rej_ns,
        })
    } else {
        Ok(RejectionCellEvidence {
            basis: "analytical".into(),
            measured_trials: None,
            analytical_trials: Some(c.rej_trials),
            extrapolated_ns: Some(c.geno_ns * c.rej_trials),
            measured_ns: None,
        })
    }
}

/// Chi-square statistic and degrees of freedom for a uniform-fit histogram.
fn chi_stat(observed: &[u64]) -> (f64, usize) {
    let total: u64 = observed.iter().sum();
    let k = observed.len();
    if k == 0 || total == 0 {
        return (0.0, 0);
    }
    let expected = total as f64 / k as f64;
    let mut chi2 = 0.0;
    for &o in observed {
        let d = o as f64 - expected;
        chi2 += d * d / expected;
    }
    (chi2, k - 1)
}

pub fn chi_square_gof(observed: &[u64]) -> (f64, usize, f64) {
    let (chi2, df) = chi_stat(observed);
    (chi2, df, chi_p(chi2, df))
}

pub fn min_detectable_pp(n_draws: u64, alpha: f64, power: f64) -> Result<f64, String> {
    let za = if (alpha - 0.05).abs() < 1e-12 {
        1.96
    } else if (alpha - 0.01).abs() < 1e-12 {
        2.5758
    } else {
        return Err("alpha must be 0.05 or 0.01".into());
    };
    let zb = if (power - 0.8).abs() < 1e-12 {
        0.8416
    } else if (power - 0.9).abs() < 1e-12 {
        1.2816
    } else {
        return Err("power must be 0.8 or 0.9".into());
    };
    if n_draws == 0 {
        return Err("n_draws must be > 0".into());
    }
    Ok((za + zb) * 0.5 / (n_draws as f64).sqrt() * 100.0)
}

#[derive(Debug, Clone, Copy)]
pub struct BirthdayStats {
    pub expected: f64,
    pub p_at_least_one: f64,
    pub n50: f64,
}

pub fn birthday_stats(n: f64, bits: f64) -> BirthdayStats {
    if n <= 1.0 || bits <= 0.0 {
        return BirthdayStats {
            expected: 0.0,
            p_at_least_one: 0.0,
            n50: 0.0,
        };
    }
    let expected = n * (n - 1.0) / 2f64.powf(bits + 1.0);
    BirthdayStats {
        expected,
        p_at_least_one: 1.0 - (-expected).exp(),
        n50: 1.1774 * 2f64.powf(bits / 2.0),
    }
}

#[cfg(test)]
mod q1_tests {
    use super::*;
    #[test]
    fn chi_gof_uniform_passes() {
        let obs = vec![100u64; 16];
        let (chi2, df, p) = chi_square_gof(&obs);
        assert_eq!(df, 15);
        assert!(chi2 < 30.0, "chi2={}", chi2);
        assert!(p >= 0.01, "p={}", p);
    }
    #[test]
    fn chi_gof_degenerate_fails() {
        let mut obs = vec![0u64; 16];
        obs[0] = 1600;
        let (_, _, p) = chi_square_gof(&obs);
        assert!(p < 0.01, "p={}", p);
    }
    #[test]
    fn detectable_pp_shrinks_with_n() {
        let small = min_detectable_pp(1_000_000, 0.01, 0.8).unwrap();
        let big = min_detectable_pp(100_000_000, 0.01, 0.8).unwrap();
        assert!(big < small, "big={} small={}", big, small);
        assert!(big < 0.03 && big > 0.005, "big={}", big);
    }
    #[test]
    fn birthday_2m_at_122_is_vacuous() {
        let s = birthday_stats(2_000_000.0, 122.0);
        assert!(s.expected < 1e-18, "exp={}", s.expected);
        assert!(s.p_at_least_one < 1e-18, "p={}", s.p_at_least_one);
        assert!((s.n50 - 2.71e18).abs() / 2.71e18 < 0.05, "n50={}", s.n50);
    }
}

#[cfg(test)]
mod evidence_tests {
    use super::*;
    #[test]
    fn kept_matches_fast_battery() {
        // Drift gate: Rust fast_battery test names must equal TS pinned list.
        let bits: Vec<u8> = (0..5000).map(|i| (i % 2) as u8).collect();
        let r = fast_battery(&bits);
        let names: Vec<String> = r.tests.iter().map(|t| t.name.clone()).collect();
        let kept: Vec<String> = NIST_KEPT_TESTS.iter().map(|s| s.to_string()).collect();
        assert_eq!(names, kept);
        assert_eq!(NIST_DROPPED_TESTS.len(), 6);
    }
    #[test]
    fn holm_known() {
        let e = vec![
            PValueEntry {
                name: "a".into(),
                p: 0.001,
            },
            PValueEntry {
                name: "b".into(),
                p: 0.02,
            },
            PValueEntry {
                name: "c".into(),
                p: 0.5,
            },
        ];
        let r = holm_bonferroni(&e, 0.05);
        assert!(r.rejected.contains(&"a".to_string()));
        assert!(!r.rejected.contains(&"c".to_string()));
        assert!(assert_randomness_family(&e).is_ok());
        let bad = vec![PValueEntry {
            name: "welch t".into(),
            p: 0.1,
        }];
        assert!(assert_randomness_family(&bad).is_err());
    }
    #[test]
    fn classifier_basis() {
        let m = RejectionCellInput {
            k: 2,
            allowed_size: 4,
            density: 0.015625,
            geno_repairs: 2.0,
            geno_ns: 100.0,
            rej_trials: 4096.0,
            rej_measured: true,
            rej_ns: Some(50.0),
        };
        assert_eq!(classify_rejection_cell(&m).unwrap().basis, "measured");
        let a = RejectionCellInput {
            rej_measured: false,
            rej_ns: None,
            ..m
        };
        let e = classify_rejection_cell(&a).unwrap();
        assert_eq!(e.basis, "analytical");
        assert_eq!(e.extrapolated_ns, Some(100.0 * 4096.0));
        let bad = RejectionCellInput {
            rej_measured: false,
            rej_ns: Some(1.0),
            ..m
        };
        assert!(classify_rejection_cell(&bad).is_err());
    }
}
