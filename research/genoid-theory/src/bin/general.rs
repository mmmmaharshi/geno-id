use serde_json::json;
use std::collections::{HashMap, HashSet};

const D: usize = 3;

struct Factor {
    vars: Vec<usize>,
    allowed: HashSet<Vec<u8>>,
}

fn allowed_from(vars: &[usize], pred: fn(&[u8]) -> bool, d: usize, out: &mut Vec<Factor>) {
    let mut tuples = HashSet::new();
    let mut a = vec![0u8; vars.len()];
    let total = d.pow(vars.len() as u32);
    for x in 0..total {
        let mut y = x;
        for i in (0..vars.len()).rev() {
            a[i] = (y % d) as u8;
            y /= d;
        }
        if pred(&a) {
            tuples.insert(a.clone());
        }
    }
    out.push(Factor { vars: vars.to_vec(), allowed: tuples });
}

fn path(n: usize) -> Vec<Factor> {
    let mut f = Vec::new();
    for i in 0..n - 1 {
        allowed_from(&[i, i + 1], |a| (a[0] as usize + a[1] as usize) % D != 0, D, &mut f);
    }
    f
}

fn cycle(n: usize) -> Vec<Factor> {
    let mut f = path(n);
    allowed_from(&[n - 1, 0], |a| (a[0] as usize + a[1] as usize) % D != 0, D, &mut f);
    f
}

fn k44(n: usize) -> Vec<Factor> {
    let h = n / 2;
    let mut f = Vec::new();
    for a in 0..h {
        for b in h..n {
            allowed_from(&[a, b], |x| x[0] != x[1], D, &mut f);
        }
    }
    f
}

fn grid3() -> (usize, Vec<Factor>) {
    let n = 9;
    let mut f = Vec::new();
    for r in 0..3 {
        for c in 0..3 {
            let v = r * 3 + c;
            if c < 2 {
                allowed_from(&[v, v + 1], |a| (a[0] as usize + a[1] as usize) % D != 0, D, &mut f);
            }
            if r < 2 {
                allowed_from(&[v, v + 3], |a| (a[0] as usize + a[1] as usize) % D != 0, D, &mut f);
            }
        }
    }
    (n, f)
}

fn min_fill_order(n: usize, factors: &[Factor]) -> (Vec<usize>, usize) {
    let mut adj = vec![vec![false; n]; n];
    for f in factors {
        for i in 0..f.vars.len() {
            for j in i + 1..f.vars.len() {
                let (a, b) = (f.vars[i], f.vars[j]);
                adj[a][b] = true;
                adj[b][a] = true;
            }
        }
    }
    let mut remaining: Vec<usize> = (0..n).collect();
    let mut order = Vec::with_capacity(n);
    let mut width = 0usize;
    while !remaining.is_empty() {
        let mut best = remaining[0];
        let mut best_key = (usize::MAX, usize::MAX);
        for &v in &remaining {
            let neigh: Vec<usize> = remaining.iter().copied().filter(|u| *u != v && adj[v][*u]).collect();
            let mut fill = 0usize;
            for i in 0..neigh.len() {
                for j in i + 1..neigh.len() {
                    if !adj[neigh[i]][neigh[j]] {
                        fill += 1;
                    }
                }
            }
            let key = (fill, neigh.len());
            if key < best_key {
                best_key = key;
                best = v;
            }
        }
        let neigh: Vec<usize> = remaining.iter().copied().filter(|u| *u != best && adj[best][*u]).collect();
        width = width.max(neigh.len());
        for i in 0..neigh.len() {
            for j in i + 1..neigh.len() {
                adj[neigh[i]][neigh[j]] = true;
                adj[neigh[j]][neigh[i]] = true;
            }
        }
        remaining.retain(|u| *u != best);
        order.push(best);
    }
    (order, width)
}

struct Counter<'a> {
    factors: &'a [Factor],
    order: &'a [usize],
    frontier: Vec<Vec<usize>>,
    memo: HashMap<(usize, Vec<u8>), u64>,
    calls: u64,
}

impl<'a> Counter<'a> {
    fn new(n: usize, order: &'a [usize], factors: &'a [Factor]) -> Self {
        let mut pos = vec![0usize; n];
        for (i, v) in order.iter().enumerate() {
            pos[*v] = i;
        }
        let mut frontier = vec![Vec::new(); n];
        for i in 0..n {
            let later: HashSet<usize> = order[i..].iter().copied().collect();
            let mut set = HashSet::new();
            for f in factors {
                if f.vars.iter().any(|v| later.contains(v)) {
                    for v in &f.vars {
                        if pos[*v] < i {
                            set.insert(*v);
                        }
                    }
                }
            }
            let mut v: Vec<usize> = set.into_iter().collect();
            v.sort();
            frontier[i] = v;
        }
        Counter { factors, order, frontier, memo: HashMap::new(), calls: 0 }
    }

    fn consistent(&self, a: &[Option<u8>]) -> bool {
        for f in self.factors {
            if f.vars.iter().all(|v| a[*v].is_some()) {
                let t: Vec<u8> = f.vars.iter().map(|v| a[*v].unwrap()).collect();
                if !f.allowed.contains(&t) {
                    return false;
                }
            }
        }
        true
    }

    fn count(&mut self, i: usize, a: &mut Vec<Option<u8>>) -> u64 {
        self.calls += 1;
        if i == self.order.len() {
            return 1;
        }
        let key: Vec<u8> = self.frontier[i].iter().map(|v| a[*v].unwrap_or(255)).collect();
        if let Some(c) = self.memo.get(&(i, key.clone())) {
            return *c;
        }
        let v = self.order[i];
        let mut sum = 0u64;
        for val in 0..D {
            a[v] = Some(val as u8);
            if self.consistent(a) {
                sum += self.count(i + 1, a);
            }
        }
        a[v] = None;
        self.memo.insert((i, key), sum);
        sum
    }

    fn sample(&mut self, a: &mut Vec<Option<u8>>) -> Vec<u8> {
        for i in 0..self.order.len() {
            let v = self.order[i];
            let mut counts = [0u64; D];
            let mut total = 0u64;
            for val in 0..D {
                a[v] = Some(val as u8);
                if self.consistent(a) {
                    counts[val] = self.count(i + 1, a);
                    total += counts[val];
                }
            }
            let j = bounded(total);
            let mut pick = 0usize;
            let mut acc = 0u64;
            for val in 0..D {
                acc += counts[val];
                if j < acc {
                    pick = val;
                    break;
                }
            }
            a[v] = Some(pick as u8);
        }
        a.iter().map(|x| x.unwrap()).collect()
    }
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

fn enumerate(n: usize, factors: &[Factor]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for x in 0..D.pow(n as u32) {
        let mut y = x;
        let mut a = vec![0u8; n];
        for i in (0..n).rev() {
            a[i] = (y % D) as u8;
            y /= D;
        }
        let ok = factors.iter().all(|f| {
            let t: Vec<u8> = f.vars.iter().map(|v| a[*v]).collect();
            f.allowed.contains(&t)
        });
        if ok {
            out.push(a);
        }
    }
    out
}

fn measure(name: &str, n: usize, factors: Vec<Factor>, samples: usize) -> serde_json::Value {
    let (order, width) = min_fill_order(n, &factors);
    let mut counter = Counter::new(n, &order, &factors);
    let mut a = vec![None; n];
    let z = counter.count(0, &mut a);
    let solutions = enumerate(n, &factors);
    assert_eq!(z as usize, solutions.len());
    assert_eq!(solutions.len(), z as usize);

    let mut arr = vec![None; n];
    let mut sampled = Vec::with_capacity(samples);
    for _ in 0..samples {
        let s = counter.sample(&mut arr);
        sampled.push(s);
        for x in arr.iter_mut() {
            *x = None;
        }
    }
    let index: HashMap<&Vec<u8>, usize> = solutions.iter().enumerate().map(|(i, v)| (v, i)).collect();
    let mut counts = vec![0u64; solutions.len()];
    for s in &sampled {
        if let Some(i) = index.get(s) {
            counts[*i] += 1;
        }
    }
    let m = samples as f64;
    let zf = solutions.len() as f64;
    let tv: f64 = counts.iter().map(|c| (*c as f64 / m - 1.0 / zf).abs()).sum::<f64>() / 2.0;
    let mut worst = 0.0f64;
    for i in 0..n {
        for val in 0..D {
            let emp = sampled.iter().filter(|s| s[i] as usize == val).count() as f64 / m;
            let exact = solutions.iter().filter(|s| s[i] as usize == val).count() as f64 / zf;
            worst = worst.max((emp - exact).abs());
        }
    }
    json!({
        "name": name,
        "n": n,
        "width": width,
        "solutions": solutions.len(),
        "count": z,
        "tv": tv,
        "marginal_max_error": worst,
        "samples": samples,
        "memo_keys": counter.memo.len(),
        "count_calls": counter.calls,
        "conditional_draws_per_sample": n,
    })
}

fn main() {
    let samples = 200_000usize;
    let path = measure("path8", 8, path(8), samples);
    let cycle = measure("cycle8", 8, cycle(8), samples);
    let k44 = measure("k44", 8, k44(8), samples);
    let (gn, gf) = grid3();
    let grid = measure("grid3x3", gn, gf, samples);
    let doc = json!({
        "experiment": "genoid-general-constraint-graph",
        "method": "recursive conditioning with min-fill order and frontier memoization",
        "path": path,
        "cycle": cycle,
        "k44": k44,
        "grid": grid,
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write("results/genoid-general.json", serde_json::to_string_pretty(&doc).unwrap() + "\n").unwrap();
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
    assert!(path["tv"].as_f64().unwrap() < 0.06);
    assert!(cycle["tv"].as_f64().unwrap() < 0.06);
    assert!(k44["tv"].as_f64().unwrap() < 0.06);
    assert!(grid["tv"].as_f64().unwrap() < 0.06);
}
