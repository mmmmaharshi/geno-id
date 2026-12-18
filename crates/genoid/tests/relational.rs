//! Relational-layout conformance: uniformity, integrity, validation.

use genoid::{
    complete_layout, gen_relational_sealed, gen_relational_sealed_at, gen_relational_single,
    read_field_u64, to_uuid_string, uuid_to_bytes, verify_relational, verify_relational_sealed,
    Constraint, Entropy, FieldType, RelationalIdGenerator, RelationalLayout, SeededRng, V8Field,
    V8Relation,
};
use std::cell::RefCell;
use std::rc::Rc;

fn f(
    name: &str,
    start: usize,
    length: usize,
    ftype: FieldType,
    allowed: Option<Vec<u64>>,
) -> V8Field {
    V8Field {
        name: name.into(),
        start,
        length,
        ftype,
        constraint: allowed.map(|a| Constraint {
            allowed: Some(a),
            ..Default::default()
        }),
        value: None,
    }
}

fn layout() -> RelationalLayout {
    let base = complete_layout(
        "relational",
        vec![
            f("shard", 0, 4, FieldType::Shard, Some((0..4).collect())),
            f("region", 4, 4, FieldType::Shard, Some((0..4).collect())),
            f("mac", 66, 32, FieldType::Mac, None),
        ],
    );
    let allowed = vec![
        vec![0, 0],
        vec![0, 1],
        vec![1, 0],
        vec![1, 2],
        vec![2, 1],
        vec![2, 3],
        vec![3, 2],
        vec![3, 3],
    ];
    RelationalLayout::new(
        base,
        vec![V8Relation {
            name: "shard-region".into(),
            fields: vec!["shard".into(), "region".into()],
            allowed,
        }],
    )
    .unwrap()
}

#[test]
fn relation_tuples_are_uniform() {
    let layout = layout();
    let allowed = layout.relations[0].allowed.clone();
    let shard = layout
        .base
        .fields
        .iter()
        .find(|f| f.name == "shard")
        .unwrap();
    let region = layout
        .base
        .fields
        .iter()
        .find(|f| f.name == "region")
        .unwrap();
    let n = 100_000usize;
    let mut counts = vec![0usize; allowed.len()];
    for _ in 0..n {
        let id = gen_relational_single(&layout);
        let b = uuid_to_bytes(&id).unwrap();
        let tuple = vec![read_field_u64(&b, shard), read_field_u64(&b, region)];
        let i = allowed.iter().position(|t| *t == tuple).expect("relation");
        counts[i] += 1;
        verify_relational(&id, &layout).unwrap();
    }
    let expected = n as f64 / allowed.len() as f64;
    let chi2: f64 = counts
        .iter()
        .map(|c| (*c as f64 - expected).powi(2) / expected)
        .sum();
    assert!(chi2 < 30.0, "chi2 {chi2}");
}

#[test]
fn sealed_relation_roundtrip_and_tamper() {
    let layout = layout();
    let key = [7u8; 32];
    let id = gen_relational_sealed(&layout, &key).unwrap();
    verify_relational_sealed(&id, &layout, &key).unwrap();

    let b = uuid_to_bytes(&id).unwrap();
    let shard = layout
        .base
        .fields
        .iter()
        .find(|f| f.name == "shard")
        .unwrap();
    let region = layout
        .base
        .fields
        .iter()
        .find(|f| f.name == "region")
        .unwrap();
    let mut bad = b;
    bad[region.start / 8] ^= 1 << (7 - (region.start % 8));
    let tampered = to_uuid_string(&bad);
    assert!(verify_relational_sealed(&tampered, &layout, &key).is_err());

    let mut bad = b;
    let mac = layout.base.fields.iter().find(|f| f.name == "mac").unwrap();
    bad[mac.start / 8] ^= 1 << (7 - (mac.start % 8));
    assert!(verify_relational_sealed(&to_uuid_string(&bad), &layout, &key).is_err());

    let wrong = [9u8; 32];
    assert!(verify_relational_sealed(&id, &layout, &wrong).is_err());
    assert!(read_field_u64(&b, shard) < 4);
}

#[test]
fn validation_rejects_bad_relations() {
    let base = complete_layout(
        "bad",
        vec![
            f("shard", 0, 4, FieldType::Shard, Some((0..4).collect())),
            f("mac", 66, 32, FieldType::Mac, None),
        ],
    );
    let unknown = RelationalLayout::new(
        base.clone(),
        vec![V8Relation {
            name: "r".into(),
            fields: vec!["missing".into()],
            allowed: vec![vec![0]],
        }],
    );
    assert!(unknown.is_err());

    let out_of_set = RelationalLayout::new(
        base.clone(),
        vec![V8Relation {
            name: "r".into(),
            fields: vec!["shard".into()],
            allowed: vec![vec![9]],
        }],
    );
    assert!(out_of_set.is_err());

    let mac_relation = RelationalLayout::new(
        base,
        vec![V8Relation {
            name: "r".into(),
            fields: vec!["mac".into()],
            allowed: vec![vec![0]],
        }],
    );
    assert!(mac_relation.is_err());
}

fn rel(name: &str, fields: &[&str], allowed: Vec<Vec<u64>>) -> V8Relation {
    V8Relation {
        name: name.into(),
        fields: fields.iter().map(|f| (*f).to_string()).collect(),
        allowed,
    }
}

fn overlapping_layout() -> RelationalLayout {
    let base = complete_layout(
        "overlap",
        vec![
            f("a", 0, 4, FieldType::Shard, Some((0..4).collect())),
            f("b", 4, 4, FieldType::Shard, Some((0..4).collect())),
            f("c", 8, 4, FieldType::Shard, Some((0..4).collect())),
        ],
    );
    let mut ab = Vec::new();
    let mut bc = Vec::new();
    for x in 0..4u64 {
        for y in 0..4u64 {
            if (x + y) % 3 != 0 {
                ab.push(vec![x, y]);
            }
            if (x + y) % 3 != 1 {
                bc.push(vec![x, y]);
            }
        }
    }
    RelationalLayout::new(
        base,
        vec![rel("ab", &["a", "b"], ab), rel("bc", &["b", "c"], bc)],
    )
    .unwrap()
}

fn overlapping_solutions(layout: &RelationalLayout) -> Vec<(u64, u64, u64)> {
    let mut out = Vec::new();
    for a in 0..4u64 {
        for b in 0..4u64 {
            for c in 0..4u64 {
                let ok = layout.relations.iter().all(|r| {
                    let tuple: Vec<u64> = r
                        .fields
                        .iter()
                        .map(|name| match name.as_str() {
                            "a" => a,
                            "b" => b,
                            _ => c,
                        })
                        .collect();
                    r.allowed.contains(&tuple)
                });
                if ok {
                    out.push((a, b, c));
                }
            }
        }
    }
    out
}

#[test]
fn overlapping_relations_are_jointly_uniform() {
    let layout = overlapping_layout();
    let solutions = overlapping_solutions(&layout);
    assert_eq!(solutions.len(), 27);
    let fa = layout.base.fields.iter().find(|f| f.name == "a").unwrap();
    let fb = layout.base.fields.iter().find(|f| f.name == "b").unwrap();
    let fc = layout.base.fields.iter().find(|f| f.name == "c").unwrap();
    let n = 50_000usize;
    let mut counts = std::collections::HashMap::new();
    for _ in 0..n {
        let id = gen_relational_single(&layout);
        verify_relational(&id, &layout).unwrap();
        let bytes = uuid_to_bytes(&id).unwrap();
        let tuple = (
            read_field_u64(&bytes, fa),
            read_field_u64(&bytes, fb),
            read_field_u64(&bytes, fc),
        );
        assert!(solutions.contains(&tuple), "generated {tuple:?}");
        *counts.entry(tuple).or_insert(0usize) += 1;
    }
    assert_eq!(counts.len(), solutions.len());
    let expected = n as f64 / solutions.len() as f64;
    let chi2: f64 = solutions
        .iter()
        .map(|t| {
            let c = *counts.get(t).unwrap_or(&0) as f64;
            (c - expected).powi(2) / expected
        })
        .sum();
    assert!(chi2 < 60.0, "chi2 {chi2}");
}

struct CountingSeeded {
    inner: SeededRng,
    bytes: Rc<RefCell<usize>>,
}

impl CountingSeeded {
    fn new(seed0: u32, seed1: u32) -> (Self, Rc<RefCell<usize>>) {
        let bytes = Rc::new(RefCell::new(0usize));
        (
            Self {
                inner: SeededRng::new(seed0, seed1),
                bytes: Rc::clone(&bytes),
            },
            bytes,
        )
    }
}

impl Entropy for CountingSeeded {
    fn fill(&mut self, buf: &mut [u8]) {
        self.inner.fill(buf);
        *self.bytes.borrow_mut() += buf.len();
    }
}

fn expected_bits(n: u128) -> f64 {
    let mut rem = 1u128 % n;
    let mut total = 0.0f64;
    for d in 0..600 {
        total += (rem as f64) * 2f64.powi(-d);
        rem = (rem << 1) % n;
    }
    total
}

#[test]
fn overlapping_relations_use_one_joint_entropy_optimal_draw() {
    let layout = overlapping_layout();
    assert_eq!(layout.relation_count().unwrap(), 27);

    let fixed = RelationalLayout::new(
        layout.base.clone(),
        vec![rel("fixed", &["a", "b"], vec![vec![0, 0]])],
    )
    .unwrap();
    assert_eq!(fixed.relation_count().unwrap(), 1);

    let n = 2_000usize;
    let now = 1_700_000_000_000u64;

    let (entropy, baseline_bytes) = CountingSeeded::new(0x1234, 0x5678);
    let mut baseline = RelationalIdGenerator::new(fixed, entropy).unwrap();
    for _ in 0..n {
        let id = baseline.next_at(now).unwrap();
        verify_relational(&id, baseline.layout()).unwrap();
    }
    let baseline_bits = (*baseline_bytes.borrow() as f64) * 8.0 / n as f64;

    let (entropy, overlap_bytes) = CountingSeeded::new(0x1234, 0x5678);
    let mut generator = RelationalIdGenerator::new(layout, entropy).unwrap();
    for _ in 0..n {
        let id = generator.next_at(now).unwrap();
        verify_relational(&id, generator.layout()).unwrap();
    }
    let overlap_bits = (*overlap_bytes.borrow() as f64) * 8.0 / n as f64;

    let total = 27u128 << 110;
    let expected = expected_bits(total);
    assert!(
        (overlap_bits - expected).abs() < 0.35,
        "overlap bits {overlap_bits:.3}, expected {expected:.3}"
    );
    assert!(overlap_bits < 118.0, "overlap bits {overlap_bits:.3}");
    assert!(overlap_bits > baseline_bits + 2.0);
}

#[test]
fn overlapping_relations_generator_is_uniform() {
    let layout = overlapping_layout();
    let solutions = overlapping_solutions(&layout);
    let fa = layout.base.fields.iter().find(|f| f.name == "a").unwrap();
    let fb = layout.base.fields.iter().find(|f| f.name == "b").unwrap();
    let fc = layout.base.fields.iter().find(|f| f.name == "c").unwrap();
    let n = 27_000usize;
    let mut generator =
        RelationalIdGenerator::new(layout.clone(), SeededRng::new(0xC0FFEE, 0x1234)).unwrap();
    let mut counts = std::collections::HashMap::new();
    for _ in 0..n {
        let id = generator.next_at(1_700_000_000_000).unwrap();
        verify_relational(&id, &layout).unwrap();
        let bytes = uuid_to_bytes(&id).unwrap();
        let tuple = (
            read_field_u64(&bytes, fa),
            read_field_u64(&bytes, fb),
            read_field_u64(&bytes, fc),
        );
        assert!(solutions.contains(&tuple), "generated {tuple:?}");
        *counts.entry(tuple).or_insert(0usize) += 1;
    }
    assert_eq!(counts.len(), solutions.len());
    let expected = n as f64 / solutions.len() as f64;
    let chi2: f64 = solutions
        .iter()
        .map(|t| {
            let c = *counts.get(t).unwrap_or(&0) as f64;
            (c - expected).powi(2) / expected
        })
        .sum();
    assert!(chi2 < 80.0, "chi2 {chi2}");
}

#[test]
fn overlapping_relation_golden_stream_matches() {
    let layout = overlapping_layout();
    let mut generator =
        RelationalIdGenerator::new(layout.clone(), SeededRng::new(0xDEADBEEF, 0x4F15F00D)).unwrap();
    let ids: Vec<String> = (0..8)
        .map(|_| generator.next_at(1_700_000_000_000).unwrap())
        .collect();
    let expected = [
        "13059ad4-0d74-8aa3-9a23-c89d525aac5a",
        "220044cd-c6b6-8d1e-977b-bb4e3d2e58ac",
        "320db108-ed6f-8c97-b81a-a7859bcc376a",
        "23053545-8e15-865d-b4e3-54d4d0ad2f19",
        "1125c945-0245-81da-bbf7-c6dea68b50f3",
        "22335312-01ed-86bf-b289-44418178281e",
        "1032b6b6-00da-81c5-bc98-e0a7f43007bb",
        "311454a7-d4c3-8af7-afe3-41ef14b66a32",
    ];
    assert_eq!(ids, expected.map(String::from));
    for id in &ids {
        verify_relational(id, &layout).unwrap();
    }
}

#[test]
fn contradictory_relations_are_rejected() {
    let base = complete_layout(
        "contradiction",
        vec![
            f("a", 0, 4, FieldType::Shard, Some((0..4).collect())),
            f("b", 4, 4, FieldType::Shard, Some((0..4).collect())),
            f("c", 8, 4, FieldType::Shard, Some((0..4).collect())),
        ],
    );
    let layout = RelationalLayout::new(
        base,
        vec![
            rel("ab", &["a", "b"], vec![vec![0, 0]]),
            rel("bc", &["b", "c"], vec![vec![0, 1]]),
            rel("ac", &["a", "c"], vec![vec![1, 1]]),
        ],
    );
    assert!(layout.is_err());
}

fn graph_layout(
    name: &str,
    n: usize,
    edges: &[(usize, usize)],
    inequality: bool,
) -> RelationalLayout {
    let fields: Vec<V8Field> = (0..n)
        .map(|i| {
            f(
                &format!("v{i}"),
                i * 4,
                4,
                FieldType::Shard,
                Some((0..3).collect()),
            )
        })
        .collect();
    let base = complete_layout(name, fields);
    let relations = edges
        .iter()
        .enumerate()
        .map(|(i, (a, b))| {
            let mut allowed = Vec::new();
            for x in 0..3u64 {
                for y in 0..3u64 {
                    let ok = if inequality { x != y } else { (x + y) % 3 != 0 };
                    if ok {
                        allowed.push(vec![x, y]);
                    }
                }
            }
            let fa = format!("v{a}");
            let fb = format!("v{b}");
            rel(&format!("e{i}"), &[&fa, &fb], allowed)
        })
        .collect();
    RelationalLayout::new(base, relations).unwrap()
}

#[test]
fn shipped_count_matches_measured_graphs() {
    let path_edges: Vec<(usize, usize)> = (0..7).map(|i| (i, i + 1)).collect();
    let mut cycle_edges = path_edges.clone();
    cycle_edges.push((7, 0));
    let grid_edges = vec![
        (0, 1),
        (1, 2),
        (3, 4),
        (4, 5),
        (6, 7),
        (7, 8),
        (0, 3),
        (3, 6),
        (1, 4),
        (4, 7),
        (2, 5),
        (5, 8),
    ];
    let mut k44_edges = Vec::new();
    for a in 0..4 {
        for b in 4..8 {
            k44_edges.push((a, b));
        }
    }

    let path = graph_layout("path8", 8, &path_edges, false);
    let cycle = graph_layout("cycle8", 8, &cycle_edges, false);
    let grid = graph_layout("grid3", 9, &grid_edges, false);
    let k44 = graph_layout("k44", 8, &k44_edges, true);

    assert_eq!(path.relation_count().unwrap(), 384);
    assert_eq!(cycle.relation_count().unwrap(), 258);
    assert_eq!(grid.relation_count().unwrap(), 246);
    assert_eq!(k44.relation_count().unwrap(), 90);

    assert_eq!(path.induced_width().unwrap(), 1);
    assert_eq!(cycle.induced_width().unwrap(), 2);
    assert_eq!(grid.induced_width().unwrap(), 3);
    assert_eq!(k44.induced_width().unwrap(), 4);
}

fn brute_force_count(layout: &RelationalLayout, n: usize) -> u128 {
    let mut total = 0u128;
    for code in 0..3u32.pow(n as u32) {
        let mut rest = code;
        let mut values = vec![0u64; n];
        for i in (0..n).rev() {
            values[i] = (rest % 3) as u64;
            rest /= 3;
        }
        let ok = layout.relations.iter().all(|r| {
            let tuple: Vec<u64> = r
                .fields
                .iter()
                .map(|name| values[name[1..].parse::<usize>().unwrap()])
                .collect();
            r.allowed.contains(&tuple)
        });
        if ok {
            total += 1;
        }
    }
    total
}

#[test]
fn random_factor_graph_counts_match_brute_force() {
    let mut seed = 0x5EED_1234_ABCD_0001u64;
    let mut checked = 0usize;
    for _ in 0..1000 {
        let n = 6usize;
        let mut edges: Vec<(usize, usize)> = Vec::new();
        for _ in 0..7 {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let a = (seed as usize) % n;
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let b = (seed as usize) % n;
            if a != b
                && !edges
                    .iter()
                    .any(|(x, y)| (*x == a && *y == b) || (*x == b && *y == a))
            {
                edges.push((a, b));
            }
        }
        if edges.is_empty() {
            continue;
        }
        let base = complete_layout(
            "random",
            (0..n)
                .map(|i| {
                    f(
                        &format!("v{i}"),
                        i * 4,
                        4,
                        FieldType::Shard,
                        Some((0..3).collect()),
                    )
                })
                .collect(),
        );
        let mut all_vars: Vec<usize> = edges.iter().flat_map(|(a, b)| [*a, *b]).collect();
        all_vars.sort_unstable();
        all_vars.dedup();
        let mut relations: Vec<V8Relation> = edges
            .iter()
            .enumerate()
            .map(|(i, (a, b))| {
                let mut allowed = Vec::new();
                for x in 0..3u64 {
                    for y in 0..3u64 {
                        seed = seed
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        if seed & 1 == 0 {
                            allowed.push(vec![x, y]);
                        }
                    }
                }
                if allowed.is_empty() {
                    allowed.push(vec![0, 0]);
                }
                let fa = format!("v{a}");
                let fb = format!("v{b}");
                rel(&format!("e{i}"), &[&fa, &fb], allowed)
            })
            .collect();
        for v in 0..n {
            if !all_vars.contains(&v) {
                let fv = format!("v{v}");
                relations.push(rel(
                    &format!("free{v}"),
                    &[&fv],
                    (0..3u64).map(|x| vec![x]).collect(),
                ));
            }
        }
        let layout = match RelationalLayout::new(base, relations) {
            Ok(layout) => layout,
            Err(_) => continue,
        };
        let memo = layout.relation_count().unwrap();
        let brute = brute_force_count(&layout, n);
        assert_eq!(memo, brute, "memoized count differs from brute force");
        checked += 1;
    }
    assert!(checked >= 500, "checked only {checked} random graphs");
}

#[test]
fn duplicate_relation_tuples_are_rejected() {
    let l = layout();
    let mut allowed = l.relations[0].allowed.clone();
    allowed.push(allowed[0].clone());
    let dup = RelationalLayout {
        base: l.base.clone(),
        relations: vec![V8Relation {
            name: "dup".into(),
            fields: l.relations[0].fields.clone(),
            allowed,
        }],
    };
    assert!(dup.validate().is_err());
}

#[test]
fn sealed_tag_binds_the_relation_set() {
    let l = layout();
    let key = [12u8; 32];
    let sealed = gen_relational_sealed_at(&l, 1_700_000_000_000, &key).unwrap();
    verify_relational_sealed(&sealed, &l, &key).unwrap();
    let mut relaxed = l.clone();
    relaxed.relations[0].allowed.push(vec![0, 2]);
    assert!(
        verify_relational_sealed(&sealed, &relaxed, &key).is_err(),
        "a relaxed relation set must not verify the same sealed ID"
    );
}
