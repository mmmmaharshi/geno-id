//! Exhaustive distribution check for the shipped repair pass.
//!
//! Statistical tests can only bound the distance to uniform. For a constrained
//! field of width L and an admissible set of size m, the repair map is a finite
//! object: every candidate value either keeps its value or redraws from the set.
//! This test enumerates that whole object and counts exact preimages in integer
//! arithmetic, so a bias of one part in 2^L would fail.

use genoid::{
    bounded_u64, complete_layout, read_field_u64, repair_constraints_entropy, Constraint, Entropy,
    FieldType, V8Field,
};

struct ScriptedEntropy {
    words: Vec<u64>,
    next: usize,
}

impl ScriptedEntropy {
    fn new(words: Vec<u64>) -> Self {
        Self { words, next: 0 }
    }
}

impl Entropy for ScriptedEntropy {
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let word = self.words[self.next];
            self.next += 1;
            let bytes = word.to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }
}

/// A 64-bit word whose multiply-high bounded draw returns exactly `j` for `n`.
fn word_for(n: u64, j: u64) -> u64 {
    assert!(n > 1 && j < n);
    let lo = ((j as u128) << 64).div_ceil(n as u128);
    let hi = (((j as u128) + 1) << 64).div_ceil(n as u128);
    let threshold = n.wrapping_neg() % n;
    for x in lo..hi {
        let m = x * (n as u128);
        if ((m >> 64) as u64) == j && (m as u64) >= threshold {
            let word = x as u64;
            let mut probe = ScriptedEntropy::new(vec![word]);
            assert_eq!(bounded_u64(&mut probe, n), j, "word construction");
            return word;
        }
    }
    panic!("no word for n={n} j={j}");
}

fn field(name: &str, start: usize, length: usize) -> V8Field {
    V8Field {
        name: name.into(),
        start,
        length,
        ftype: FieldType::Random,
        constraint: None,
        value: None,
    }
}

fn allowed_field(name: &str, start: usize, length: usize, allowed: Vec<u64>) -> V8Field {
    V8Field {
        constraint: Some(Constraint {
            allowed: Some(allowed),
            ..Default::default()
        }),
        ..field(name, start, length)
    }
}

fn range_field(name: &str, start: usize, length: usize, min: u64, max: u64) -> V8Field {
    V8Field {
        constraint: Some(Constraint {
            min: Some(min),
            max: Some(max),
            ..Default::default()
        }),
        ..field(name, start, length)
    }
}

fn seeded_bytes() -> [u8; 16] {
    let mut bytes = [0u8; 16];
    genoid::SeededRng::new(0x5EED, 0xF00D).fill(&mut bytes);
    bytes
}

fn place(bytes: &mut [u8; 16], f: &V8Field, value: u64) {
    genoid::write_field_value(bytes, f, value);
}

#[test]
fn allowed_set_has_exact_preimages() {
    let allowed = vec![10u64, 20, 30, 40, 50];
    let f = allowed_field("s", 0, 8, allowed.clone());
    let layout = complete_layout("exhaustive-allowed", vec![f.clone()]);
    let m = allowed.len() as u64;
    let mut counts = [0u64; 256];
    let mut runs = 0u64;
    for v in 0..256u64 {
        let mut bytes = seeded_bytes();
        place(&mut bytes, &f, v);
        if allowed.contains(&v) {
            let mut entropy = ScriptedEntropy::new(vec![]);
            let repairs = repair_constraints_entropy(&layout, &mut bytes, &mut entropy);
            assert_eq!(repairs, 0, "admissible candidate must not repair");
            assert_eq!(read_field_u64(&bytes, &f), v);
            counts[v as usize] += m;
            runs += 1;
        } else {
            for j in 0..m {
                let mut bytes = seeded_bytes();
                place(&mut bytes, &f, v);
                let mut entropy = ScriptedEntropy::new(vec![word_for(m, j)]);
                let repairs = repair_constraints_entropy(&layout, &mut bytes, &mut entropy);
                assert_eq!(repairs, 1);
                let out = read_field_u64(&bytes, &f);
                assert_eq!(out, allowed[j as usize], "redraw index {j}");
                counts[out as usize] += 1;
                runs += 1;
            }
        }
    }
    for a in &allowed {
        // Every admissible value has exactly 2^8 weighted preimages.
        assert_eq!(counts[*a as usize], 256, "value {a}");
    }
    for (v, c) in counts.iter().enumerate() {
        if !allowed.contains(&(v as u64)) {
            assert_eq!(*c, 0, "inadmissible value {v} was emitted");
        }
    }
    println!("allowed-set exhaustive: {runs} repair runs, 5/5 values at 256 preimages");
}

#[test]
fn range_has_exact_preimages() {
    let (min, max) = (10u64, 19);
    let f = range_field("w", 0, 8, min, max);
    let layout = complete_layout("exhaustive-range", vec![f.clone()]);
    let m = max - min + 1;
    let mut counts = [0u64; 256];
    let mut runs = 0u64;
    for v in 0..256u64 {
        let mut bytes = seeded_bytes();
        place(&mut bytes, &f, v);
        if (min..=max).contains(&v) {
            let mut entropy = ScriptedEntropy::new(vec![]);
            assert_eq!(
                repair_constraints_entropy(&layout, &mut bytes, &mut entropy),
                0
            );
            assert_eq!(read_field_u64(&bytes, &f), v);
            counts[v as usize] += m;
            runs += 1;
        } else {
            for j in 0..m {
                let mut bytes = seeded_bytes();
                place(&mut bytes, &f, v);
                let mut entropy = ScriptedEntropy::new(vec![word_for(m, j)]);
                assert_eq!(
                    repair_constraints_entropy(&layout, &mut bytes, &mut entropy),
                    1
                );
                let out = read_field_u64(&bytes, &f);
                assert_eq!(out, min + j);
                counts[out as usize] += 1;
                runs += 1;
            }
        }
    }
    for a in min..=max {
        assert_eq!(counts[a as usize], 256, "value {a}");
    }
    println!("range exhaustive: {runs} repair runs, 10/10 values at 256 preimages");
}

#[test]
fn two_fields_have_exact_joint_preimages() {
    let a1 = vec![1u64, 2, 3];
    let a2 = vec![4u64, 7, 9, 11, 15];
    let f1 = allowed_field("a", 0, 4, a1.clone());
    let f2 = allowed_field("b", 4, 4, a2.clone());
    let layout = complete_layout("exhaustive-joint", vec![f1.clone(), f2.clone()]);
    let m1 = a1.len() as u64;
    let m2 = a2.len() as u64;
    let mut counts = [[0u64; 16]; 16];
    let mut runs = 0u64;
    for v1 in 0..16u64 {
        for v2 in 0..16u64 {
            let keep1 = a1.contains(&v1);
            let keep2 = a2.contains(&v2);
            if keep1 && keep2 {
                let mut bytes = seeded_bytes();
                place(&mut bytes, &f1, v1);
                place(&mut bytes, &f2, v2);
                let mut entropy = ScriptedEntropy::new(vec![]);
                assert_eq!(
                    repair_constraints_entropy(&layout, &mut bytes, &mut entropy),
                    0
                );
                assert_eq!(read_field_u64(&bytes, &f1), v1);
                assert_eq!(read_field_u64(&bytes, &f2), v2);
                counts[v1 as usize][v2 as usize] += m1 * m2;
                runs += 1;
            } else if keep1 {
                for j2 in 0..m2 {
                    let mut bytes = seeded_bytes();
                    place(&mut bytes, &f1, v1);
                    place(&mut bytes, &f2, v2);
                    let mut entropy = ScriptedEntropy::new(vec![word_for(m2, j2)]);
                    assert_eq!(
                        repair_constraints_entropy(&layout, &mut bytes, &mut entropy),
                        1
                    );
                    assert_eq!(read_field_u64(&bytes, &f1), v1);
                    counts[v1 as usize][a2[j2 as usize] as usize] += m1;
                    runs += 1;
                }
            } else if keep2 {
                for j1 in 0..m1 {
                    let mut bytes = seeded_bytes();
                    place(&mut bytes, &f1, v1);
                    place(&mut bytes, &f2, v2);
                    let mut entropy = ScriptedEntropy::new(vec![word_for(m1, j1)]);
                    assert_eq!(
                        repair_constraints_entropy(&layout, &mut bytes, &mut entropy),
                        1
                    );
                    assert_eq!(read_field_u64(&bytes, &f2), v2);
                    counts[a1[j1 as usize] as usize][v2 as usize] += m2;
                    runs += 1;
                }
            } else {
                for j1 in 0..m1 {
                    for j2 in 0..m2 {
                        let mut bytes = seeded_bytes();
                        place(&mut bytes, &f1, v1);
                        place(&mut bytes, &f2, v2);
                        let mut entropy =
                            ScriptedEntropy::new(vec![word_for(m1, j1), word_for(m2, j2)]);
                        assert_eq!(
                            repair_constraints_entropy(&layout, &mut bytes, &mut entropy),
                            2
                        );
                        counts[a1[j1 as usize] as usize][a2[j2 as usize] as usize] += 1;
                        runs += 1;
                    }
                }
            }
        }
    }
    for a in &a1 {
        for b in &a2 {
            assert_eq!(counts[*a as usize][*b as usize], 256, "pair ({a},{b})");
        }
    }
    println!("joint exhaustive: {runs} repair runs, 15/15 pairs at 256 preimages");
}
