use serde_json::json;
use std::collections::HashMap;
use std::time::Instant;

const N: usize = 8;
const D: usize = 3;

fn rel(a: usize, b: usize) -> bool {
    (a + b) % D != 0
}

fn proper(a: usize, b: usize) -> bool {
    a != b
}

fn path_edges(n: usize) -> Vec<(usize, usize)> {
    (0..n - 1).map(|i| (i, i + 1)).collect()
}

fn cycle_edges(n: usize) -> Vec<(usize, usize)> {
    let mut e = path_edges(n);
    e.push((n - 1, 0));
    e
}

fn k44_edges(n: usize) -> Vec<(usize, usize)> {
    let h = n / 2;
    let mut e = Vec::new();
    for a in 0..h {
        for b in h..n {
            e.push((a, b));
        }
    }
    e
}

fn decode(mut x: usize, n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    for i in (0..n).rev() {
        v[i] = (x % D) as u8;
        x /= D;
    }
    v
}

fn enumerate(n: usize, edges: &[(usize, usize)], r: fn(usize, usize) -> bool) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for x in 0..D.pow(n as u32) {
        let v = decode(x, n);
        if edges.iter().all(|(a, b)| r(v[*a] as usize, v[*b] as usize)) {
            out.push(v);
        }
    }
    out
}

fn bounded(n: u64) -> u64 {
    if n == 0 {
        return 0;
    }
    let zone = u64::MAX - (u64::MAX % n);
    loop {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).expect("entropy");
        let x = u64::from_le_bytes(b);
        if x < zone {
            return x % n;
        }
    }
}

fn path_counts(n: usize, r: fn(usize, usize) -> bool) -> Vec<Vec<u64>> {
    let mut f = vec![vec![0u64; D]; n];
    for v in 0..D {
        f[n - 1][v] = 1;
    }
    for i in (0..n - 1).rev() {
        for v in 0..D {
            let mut s = 0u64;
            for u in 0..D {
                if r(v, u) {
                    s += f[i + 1][u];
                }
            }
            f[i][v] = s;
        }
    }
    f
}

fn path_sample(f: &[Vec<u64>], n: usize, r: fn(usize, usize) -> bool) -> Vec<u8> {
    let z: u64 = (0..D).map(|v| f[0][v]).sum();
    let mut j = bounded(z);
    let mut v = 0usize;
    for cand in 0..D {
        if j < f[0][cand] {
            v = cand;
            break;
        }
        j -= f[0][cand];
    }
    let mut out = vec![v as u8];
    for i in 0..n - 1 {
        let mut j = bounded(f[i][v]);
        let mut next = 0usize;
        for u in 0..D {
            if r(v, u) {
                if j < f[i + 1][u] {
                    next = u;
                    break;
                }
                j -= f[i + 1][u];
            }
        }
        out.push(next as u8);
        v = next;
    }
    out
}

fn cycle_counts(n: usize, r: fn(usize, usize) -> bool) -> Vec<Vec<Vec<u64>>> {
    let mut all = Vec::with_capacity(D);
    for s in 0..D {
        let mut g = vec![vec![0u64; D]; n];
        for v in 0..D {
            g[n - 1][v] = if r(v, s) { 1 } else { 0 };
        }
        for i in (1..n - 1).rev() {
            for v in 0..D {
                let mut sum = 0u64;
                for u in 0..D {
                    if r(v, u) {
                        sum += g[i + 1][u];
                    }
                }
                g[i][v] = sum;
            }
        }
        all.push(g);
    }
    all
}

fn cycle_sample(all: &[Vec<Vec<u64>>], n: usize, r: fn(usize, usize) -> bool) -> Vec<u8> {
    let zs: Vec<u64> = (0..D)
        .map(|s| (0..D).filter(|v| r(s, *v)).map(|v| all[s][1][v]).sum())
        .collect();
    let z: u64 = zs.iter().sum();
    let mut j = bounded(z);
    let mut s = 0usize;
    for cand in 0..D {
        if j < zs[cand] {
            s = cand;
            break;
        }
        j -= zs[cand];
    }
    let mut j = bounded(zs[s]);
    let mut v = 0usize;
    for cand in 0..D {
        if r(s, cand) {
            if j < all[s][1][cand] {
                v = cand;
                break;
            }
            j -= all[s][1][cand];
        }
    }
    let mut out = vec![s as u8, v as u8];
    for i in 1..n - 1 {
        let mut j = bounded(all[s][i][v]);
        let mut next = 0usize;
        for u in 0..D {
            if r(v, u) {
                if j < all[s][i + 1][u] {
                    next = u;
                    break;
                }
                j -= all[s][i + 1][u];
            }
        }
        out.push(next as u8);
        v = next;
    }
    out
}

fn rejection(n: usize, edges: &[(usize, usize)], r: fn(usize, usize) -> bool, samples: usize) -> (Vec<Vec<u8>>, u64) {
    let mut out = Vec::with_capacity(samples);
    let mut draws = 0u64;
    while out.len() < samples {
        let v: Vec<u8> = (0..n).map(|_| bounded(D as u64) as u8).collect();
        draws += 1;
        if edges.iter().all(|(a, b)| r(v[*a] as usize, v[*b] as usize)) {
            out.push(v);
        }
    }
    (out, draws)
}

fn tv(samples: &[Vec<u8>], solutions: &[Vec<u8>], n: usize) -> f64 {
    let index: HashMap<&Vec<u8>, usize> = solutions.iter().enumerate().map(|(i, v)| (v, i)).collect();
    let mut counts = vec![0u64; solutions.len()];
    for s in samples {
        if let Some(i) = index.get(s) {
            counts[*i] += 1;
        }
    }
    let z = solutions.len() as f64;
    let m = samples.len() as f64;
    counts.iter().map(|c| (*c as f64 / m - 1.0 / z).abs()).sum::<f64>() / 2.0
}

fn marginal_error(samples: &[Vec<u8>], solutions: &[Vec<u8>], n: usize) -> f64 {
    let m = samples.len() as f64;
    let z = solutions.len() as f64;
    let mut worst = 0.0f64;
    for i in 0..n {
        for v in 0..D {
            let emp = samples.iter().filter(|s| s[i] as usize == v).count() as f64 / m;
            let exact = solutions.iter().filter(|s| s[i] as usize == v).count() as f64 / z;
            worst = worst.max((emp - exact).abs());
        }
    }
    worst
}

fn run(name: &str, n: usize, edges: &[(usize, usize)], r: fn(usize, usize) -> bool, kind: &str) -> serde_json::Value {
    let solutions = enumerate(n, edges, r);
    let z = solutions.len();
    let samples = 200_000usize;
    let start = Instant::now();
    let generated: Vec<Vec<u8>> = match kind {
        "path" => {
            let f = path_counts(n, r);
            assert_eq!(f[0].iter().sum::<u64>() as usize, z);
            (0..samples).map(|_| path_sample(&f, n, r)).collect()
        }
        "cycle" => {
            let g = cycle_counts(n, r);
            let total: u64 = (0..D)
                .map(|s| (0..D).filter(|v| r(s, *v)).map(|v| g[s][1][v]).sum::<u64>())
                .sum();
            assert_eq!(total as usize, z);
            (0..samples).map(|_| cycle_sample(&g, n, r)).collect()
        }
        _ => {
            let (s, _) = rejection(n, edges, r, samples);
            s
        }
    };
    let elapsed = start.elapsed().as_micros();
    let drift = tv(&generated, &solutions, n);
    let margin = marginal_error(&generated, &solutions, n);
    json!({
        "name": name,
        "kind": kind,
        "solutions": z,
        "capacity_bits": (z as f64).log2(),
        "tv": drift,
        "marginal_max_error": margin,
        "samples": samples,
        "elapsed_us": elapsed,
    })
}

fn main() {
    let path = run("path8", N, &path_edges(N), rel, "path");
    let cycle = run("cycle8", N, &cycle_edges(N), rel, "cycle");
    let dense = run("k44", N, &k44_edges(N), proper, "reject");

    let n = 8;
    let edges = k44_edges(n);
    let z = enumerate(n, &edges, proper).len();
    let (_, draws) = rejection(n, &edges, proper, 10_000);

    let doc = json!({
        "experiment": "genoid-constraint-graph",
        "path": path,
        "cycle": cycle,
        "dense": dense,
        "dense_rejection": {
            "solutions": z,
            "space": D.pow(n as u32),
            "acceptance": z as f64 / D.pow(n as u32) as f64,
            "draws_for_10000": draws,
            "draws_per_sample": draws as f64 / 10_000.0,
        },
        "treewidth": { "path": 1, "cycle": 2, "k44": 4 },
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write("results/genoid-graph.json", serde_json::to_string_pretty(&doc).unwrap() + "\n").unwrap();
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
    assert!(path["tv"].as_f64().unwrap() < 0.06);
    assert!(cycle["tv"].as_f64().unwrap() < 0.06);
    assert!(path["marginal_max_error"].as_f64().unwrap() < 0.02);
    assert!(cycle["marginal_max_error"].as_f64().unwrap() < 0.02);
}
