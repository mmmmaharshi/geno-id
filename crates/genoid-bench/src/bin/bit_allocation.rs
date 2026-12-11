//! Bit-allocation experiment: Smith optimality, entropy-locality frontier, and
//! the shipped dbkey layout's position on it.
//!
//! Replaces the retired TypeScript generator. Instance generation is seeded, so
//! the artifact is reproducible with this binary alone.

use genoid::required_residual;
use genoid_shared::Mulberry32;
use serde_json::json;

const BUDGET: usize = 122;
const FORCED: [usize; 6] = [48, 49, 50, 51, 64, 65];

fn bits_for(cardinality: u64) -> usize {
    if cardinality <= 1 {
        1
    } else {
        (64 - (cardinality - 1).leading_zeros()) as usize
    }
}

fn place(order: &[(usize, u64, u64)]) -> Option<(usize, Vec<(usize, usize)>)> {
    let mut used = [false; 128];
    let mut placed = Vec::with_capacity(order.len());
    let mut depth = 0usize;
    for &(idx, cardinality, weight) in order {
        let bits = bits_for(cardinality);
        let offset = (0..=128usize.saturating_sub(bits))
            .find(|&c| (c..c + bits).all(|b| b < 128 && !FORCED.contains(&b) && !used[b]))?;
        used[offset..offset + bits].fill(true);
        depth += weight as usize * (offset + bits);
        placed.push((idx, offset));
    }
    Some((depth, placed))
}

fn permute_indices(items: &[usize]) -> Vec<Vec<usize>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut out = Vec::new();
    for i in 0..items.len() {
        let mut rest = items.to_vec();
        let head = rest.remove(i);
        for tail in permute_indices(&rest) {
            let mut perm = vec![head];
            perm.extend(tail);
            out.push(perm);
        }
    }
    out
}

fn main() {
    let mut rng = Mulberry32::new(0x5EED_0001);
    let mut records = Vec::new();
    for trial in 0..500usize {
        let count = 2 + (rng.next_f64() * 4.0) as usize;
        let fields: Vec<(u64, u64)> = (0..count)
            .map(|_| {
                let card = 1 + (rng.next_f64() * 4096.0) as u64;
                let weight = (rng.next_f64() * 100.0) as u64;
                (card, weight)
            })
            .collect();
        let structured: usize = fields.iter().map(|f| bits_for(f.0)).sum();
        if structured > 118 {
            continue;
        }
        let indexed: Vec<(usize, u64, u64)> = fields
            .iter()
            .enumerate()
            .map(|(i, &(c, w))| (i, c, w))
            .collect();
        let mut smith = indexed.clone();
        smith.sort_by(|a, b| {
            let pa = a.2 as f64 / bits_for(a.1) as f64;
            let pb = b.2 as f64 / bits_for(b.1) as f64;
            pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal)
        });
        let Some((smith_depth, _)) = place(&smith) else {
            continue;
        };
        let Some((rank_depth, _)) = place(&indexed) else {
            continue;
        };
        let brute = permute_indices(&(0..count).collect::<Vec<_>>())
            .into_iter()
            .filter_map(|p| {
                let order: Vec<(usize, u64, u64)> = p.iter().map(|&i| indexed[i]).collect();
                place(&order).map(|(d, _)| d)
            })
            .min()
            .unwrap_or(usize::MAX);
        let gap = (rank_depth as f64 - smith_depth as f64) / smith_depth as f64;
        records.push(json!({
            "instance": trial,
            "fieldCount": count,
            "structuredBits": structured,
            "smithDepth": smith_depth,
            "rankDepth": rank_depth,
            "bruteForceDepth": brute,
            "smithIsOptimal": smith_depth == brute,
            "gapVsRank": (gap * 1e6).round() / 1e6,
        }));
    }
    let n = records.len().max(1);
    let optimal = records
        .iter()
        .filter(|r| r["smithIsOptimal"] == json!(true))
        .count();
    let mut gaps: Vec<f64> = records
        .iter()
        .map(|r| r["gapVsRank"].as_f64().unwrap())
        .collect();
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let suboptimal: Vec<&serde_json::Value> = records
        .iter()
        .filter(|r| r["smithIsOptimal"] == json!(false))
        .collect();
    let excess: Vec<f64> = suboptimal
        .iter()
        .map(|r| {
            let s = r["smithDepth"].as_f64().unwrap();
            let b = r["bruteForceDepth"].as_f64().unwrap();
            ((s - b) / b * 1e6).round() / 1e6
        })
        .collect();
    let first_segment: Vec<&serde_json::Value> = records
        .iter()
        .filter(|r| r["structuredBits"].as_u64().unwrap() <= 48)
        .collect();
    let first_optimal = first_segment
        .iter()
        .filter(|r| r["smithIsOptimal"] == json!(true))
        .count();

    let mut frontier = Vec::new();
    let weights = [("tenant", 90u64), ("shard", 40), ("seq", 5), ("node", 1)];
    for extra in 0..13u64 {
        let fields = [
            (extra_tenant(extra), weights[0].1),
            (5, weights[1].1),
            (1u64 << 24, weights[2].1),
            (1u64 << 16, weights[3].1),
        ];
        let indexed: Vec<(usize, u64, u64)> = fields
            .iter()
            .enumerate()
            .map(|(i, &(c, w))| (i, c, w))
            .collect();
        let mut smith = indexed.clone();
        smith.sort_by(|a, b| {
            let pa = a.2 as f64 / bits_for(a.1) as f64;
            let pb = b.2 as f64 / bits_for(b.1) as f64;
            pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal)
        });
        let Some((depth, _)) = place(&smith) else {
            break;
        };
        let structured: usize = fields.iter().map(|f| bits_for(f.0)).sum();
        if structured > BUDGET {
            break;
        }
        let random = BUDGET - structured;
        frontier.push(json!({
            "structuredBits": structured,
            "randomBits": random,
            "weightedDepth": depth,
            "collisionProbabilityAt2M": collision(2_000_000, random),
        }));
    }

    let dbkey = [
        ("timestamp", 1u64 << 48, 0u64),
        ("shard", 5, 40),
        ("counter", 1u64 << 16, 1),
    ];
    let dbkey_bits: usize = dbkey.iter().map(|f| bits_for(f.1)).sum();
    let dbkey_random = BUDGET - dbkey_bits;
    let required = required_residual(2_000_000, 0.01);
    let doc = json!({
        "experiment": "bit-allocation",
        "description": "Smith optimality over seeded instances, the entropy-locality frontier, and the shipped dbkey position.",
        "budgetBits": BUDGET,
        "reservedBits": 6,
        "algorithm": "Smith order (weight/width descending) with first-fit placement avoiding forced version/variant bits",
        "environment": {
            "runtime": format!("rust {}", env!("CARGO_PKG_VERSION")),
            "os": std::env::consts::OS,
            "generatedAt": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        },
        "e_a1_optimality": {
            "instancesPacked": records.len(),
            "bruteForceAgreement": optimal as f64 / n as f64,
            "rankOrderWorseOn": records.iter().filter(|r| r["gapVsRank"].as_f64().unwrap() > 0.0).count(),
            "medianGapVsRankOrder": gaps.get(gaps.len() / 2).copied().unwrap_or(0.0),
            "maxGapVsRankOrder": gaps.last().copied().unwrap_or(0.0),
            "agreementWithinFirstSegment": first_optimal as f64 / first_segment.len().max(1) as f64,
            "suboptimalRelativeExcess": excess,
            "note": "rankDepth is declaration order; Smith order is compared against the exact optimum over every permutation of the same instance",
            "perInstance": records,
        },
        "e_a2_entropy_locality_frontier": {
            "note": "one schema, progressively wider tenant field; weighted depth recomputed at each width",
            "points": frontier,
        },
        "e_a3_shipped_dbkey": {
            "fields": dbkey.iter().map(|f| json!({"name": f.0, "bits": bits_for(f.1)})).collect::<Vec<_>>(),
            "structuredBits": dbkey_bits,
            "randomBits": dbkey_random,
            "requiredRandomBitsFor2MAt1Percent": required,
            "collisionProbabilityAt2M": collision(2_000_000, dbkey_random),
        },
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        "results/bit-allocation.json",
        serde_json::to_string_pretty(&doc).unwrap() + "\n",
    )
    .unwrap();
    println!(
        "wrote results/bit-allocation.json ({} instances, smith optimal {}/{} = {:.1}%)",
        records.len(),
        optimal,
        n,
        optimal as f64 * 100.0 / n as f64
    );
}

fn extra_tenant(extra: u64) -> u64 {
    1u64 << (3 + extra)
}

fn collision(n: u64, bits: usize) -> f64 {
    let pairs = (n as f64) * (n as f64 - 1.0) / 2.0;
    let space = 2f64.powi(bits as i32);
    pairs / space
}
