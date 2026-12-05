//! Conformance and empirical-proof tests for the shipped structured path.
//!
//! These tests pin the properties the paper claims: exact bounded draws,
//! uniform admissible values, uniform ranges, monotonic counters that stall
//! instead of wrapping, a clamped clock, and strict layout validation.

use std::collections::{HashMap, HashSet};

use genoid::{
    bounded_u64, complete_layout, conformance_layout, dbkey_layout, gen_genoid,
    gen_structured_many_seeded_at, repair_constraints_entropy, uuid_to_bytes, validate_layout,
    Constraint, FieldType, SeededRng, StructuredGenerator, V8Field, V8Layout,
};

fn chi_square(counts: &[u32], expected: f64) -> f64 {
    counts
        .iter()
        .map(|&c| {
            let d = c as f64 - expected;
            d * d / expected
        })
        .sum()
}

fn read_u64(bytes: &[u8; 16], layout: &V8Layout, name: &str) -> u64 {
    let f = layout.fields.iter().find(|f| f.name == name).unwrap();
    genoid::read_field_u64(bytes, f)
}

#[test]
fn bounded_draw_is_exact_for_small_bounds() {
    let mut rng = SeededRng::new(0xDEADBEEF, 0x4F15F00D);
    for n in [2u64, 3, 5, 7, 16] {
        let draws = 400_000u32;
        let mut counts = vec![0u32; n as usize];
        for _ in 0..draws {
            let v = bounded_u64(&mut rng, n);
            assert!(v < n);
            counts[v as usize] += 1;
        }
        let expected = draws as f64 / n as f64;
        let chi = chi_square(&counts, expected);
        // df = n-1; the 0.001 critical value is < 30 for n <= 16.
        assert!(chi < 30.0, "n={n} chi={chi} counts={counts:?}");
        for c in counts {
            assert!(c > 0, "n={n}: every residue must appear");
        }
    }
}

#[test]
fn bounded_draw_covers_large_bounds() {
    let mut rng = SeededRng::new(7, 11);
    let n = (1u128 << 100) + 3;
    for _ in 0..10_000 {
        assert!(genoid::bounded_u128(&mut rng, n) < n);
    }
    assert!(bounded_u64(&mut rng, u64::MAX) < u64::MAX);
}

#[test]
fn allowed_set_is_uniform_in_generated_ids() {
    let layout = complete_layout(
        "uniform5",
        vec![V8Field {
            name: "s".into(),
            start: 0,
            length: 8,
            ftype: FieldType::Shard,
            constraint: Some(Constraint {
                allowed: Some(vec![1, 2, 3, 4, 5]),
                ..Default::default()
            }),
            value: None,
        }],
    );
    let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(3, 4)).unwrap();
    let n = 200_000u32;
    let mut counts = [0u32; 5];
    for _ in 0..n {
        let id = gen.next_at(1_700_000_000_000);
        let b = uuid_to_bytes(&id).unwrap();
        let v = read_u64(&b, &layout, "s");
        assert!((1..=5).contains(&v));
        counts[(v - 1) as usize] += 1;
    }
    let expected = n as f64 / 5.0;
    let chi = chi_square(&counts, expected);
    assert!(chi < 20.0, "chi={chi} counts={counts:?}");
}

#[test]
fn range_is_uniform_and_in_bounds() {
    let layout = conformance_layout();
    let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(5, 6)).unwrap();
    let n = 100_000u32;
    let mut buckets = [0u32; 10];
    for _ in 0..n {
        let id = gen.next_at(1_700_000_000_000);
        let b = uuid_to_bytes(&id).unwrap();
        let v = read_u64(&b, &layout, "window");
        assert!((100..=4999).contains(&v), "window={v}");
        let bucket = ((v - 100) * 10 / 4900).min(9) as usize;
        buckets[bucket] += 1;
    }
    let expected = n as f64 / 10.0;
    let chi = chi_square(&buckets, expected);
    assert!(chi < 30.0, "chi={chi} buckets={buckets:?}");
}

#[test]
fn fixed_field_is_written_even_without_a_constraint() {
    let layout = conformance_layout();
    let mut entropy = SeededRng::new(9, 10);
    for _ in 0..1_000 {
        let mut b = [0u8; 16];
        entropy.fill(&mut b);
        repair_constraints_entropy(&layout, &mut b, &mut entropy);
        assert_eq!(read_u64(&b, &layout, "kind"), 9);
    }
}

#[test]
fn counter_stalls_to_next_tick_instead_of_wrapping() {
    let layout = dbkey_layout();
    let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(11, 12)).unwrap();
    let tick = 1_700_000_000_000u64;
    let mut prev: Option<(u64, u64)> = None;
    let mut ticks_seen = HashSet::new();
    let mut resets = 0usize;
    for _ in 0..70_000 {
        let id = gen.next_at(tick);
        let b = uuid_to_bytes(&id).unwrap();
        let ts = read_u64(&b, &layout, "timestamp");
        let c = read_u64(&b, &layout, "counter");
        ticks_seen.insert(ts);
        if let Some((pts, pc)) = prev {
            let ordered = ts > pts || (ts == pts && c > pc);
            assert!(ordered, "counter went backwards: {pts}/{pc} -> {ts}/{c}");
        }
        if prev.is_some_and(|(pts, _)| ts > pts) {
            assert_eq!(c, 0, "counter must reset to 0 on a new tick");
            resets += 1;
        }
        prev = Some((ts, c));
    }
    assert!(
        ticks_seen.len() > 1,
        "70k IDs must exhaust a 16-bit counter"
    );
    assert!(resets > 0);
}

#[test]
fn clock_never_moves_backwards() {
    let layout = dbkey_layout();
    let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(13, 14)).unwrap();
    let _ = gen.next_at(1_700_000_000_000);
    let id = gen.next_at(1_000);
    let b = uuid_to_bytes(&id).unwrap();
    let ts = read_u64(&b, &layout, "timestamp");
    assert!(ts >= 1_700_000_000_000, "clock regressed to {ts}");
}

#[test]
fn every_shipped_layout_holds_its_constraints() {
    for layout in [
        dbkey_layout(),
        genoid::multitenant_layout(),
        genoid::eventsourcing_layout(),
        conformance_layout(),
    ] {
        validate_layout(&layout).unwrap();
        let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(17, 18)).unwrap();
        for _ in 0..20_000 {
            let id = gen.next_at(1_700_000_000_000);
            let b = uuid_to_bytes(&id).unwrap();
            assert_eq!(b[6] >> 4, 0x8);
            assert_eq!(b[8] >> 6, 0b10);
            for f in &layout.fields {
                let v = genoid::read_field_u64(&b, f);
                if let Some(c) = &f.constraint {
                    if c.monotonic {
                        continue;
                    }
                    assert!(
                        genoid::allowed_ok(c, v),
                        "{} {} = {} violates constraint",
                        layout.name,
                        f.name,
                        v
                    );
                }
                if f.ftype == FieldType::Fixed {
                    assert_eq!(v, f.value.unwrap(), "{} {}", layout.name, f.name);
                }
            }
        }
    }
}

#[test]
fn seeded_batches_are_deterministic() {
    let layout = dbkey_layout();
    let mut a = SeededRng::new(19, 20);
    let mut b = SeededRng::new(19, 20);
    let x = gen_structured_many_seeded_at(&layout, 100, 1_700_000_000_000, &mut a);
    let y = gen_structured_many_seeded_at(&layout, 100, 1_700_000_000_000, &mut b);
    assert_eq!(x, y);
    assert_eq!(x.len(), 100);
}

#[test]
fn generated_ids_are_unique() {
    let layout = dbkey_layout();
    let mut gen = StructuredGenerator::new(layout, SeededRng::new(21, 22)).unwrap();
    let mut seen = HashSet::with_capacity(100_000);
    for _ in 0..100_000 {
        assert!(seen.insert(gen.next_at(1_700_000_000_000)));
    }
}

#[test]
fn direct_v8_is_unique_and_versioned() {
    let mut seen = HashSet::with_capacity(50_000);
    for _ in 0..50_000 {
        let id = gen_genoid();
        let b = uuid_to_bytes(&id).unwrap();
        assert_eq!(b[6] >> 4, 0x8);
        assert_eq!(b[8] >> 6, 0b10);
        assert!(seen.insert(id));
    }
}

fn field(
    name: &str,
    start: usize,
    length: usize,
    ftype: FieldType,
    constraint: Option<Constraint>,
    value: Option<u64>,
) -> V8Field {
    V8Field {
        name: name.into(),
        start,
        length,
        ftype,
        constraint,
        value,
    }
}

#[test]
fn invalid_layouts_are_rejected() {
    let cases: Vec<(&str, V8Layout)> = vec![
        (
            "allowed value exceeds width",
            V8Layout {
                name: "bad".into(),
                fields: vec![field(
                    "s",
                    0,
                    8,
                    FieldType::Shard,
                    Some(Constraint {
                        allowed: Some(vec![300]),
                        ..Default::default()
                    }),
                    None,
                )],
            },
        ),
        (
            "max exceeds width",
            V8Layout {
                name: "bad".into(),
                fields: vec![field(
                    "s",
                    0,
                    8,
                    FieldType::Shard,
                    Some(Constraint {
                        min: Some(10),
                        max: Some(999),
                        ..Default::default()
                    }),
                    None,
                )],
            },
        ),
        (
            "monotonic on a shard",
            V8Layout {
                name: "bad".into(),
                fields: vec![field(
                    "s",
                    0,
                    8,
                    FieldType::Shard,
                    Some(Constraint {
                        monotonic: true,
                        ..Default::default()
                    }),
                    None,
                )],
            },
        ),
        (
            "counter too wide",
            V8Layout {
                name: "bad".into(),
                fields: vec![field(
                    "c",
                    0,
                    65,
                    FieldType::Counter,
                    Some(Constraint {
                        monotonic: true,
                        ..Default::default()
                    }),
                    None,
                )],
            },
        ),
        (
            "counter without monotonic",
            V8Layout {
                name: "bad".into(),
                fields: vec![field("c", 0, 8, FieldType::Counter, None, None)],
            },
        ),
        (
            "fixed value exceeds width",
            V8Layout {
                name: "bad".into(),
                fields: vec![field("k", 0, 4, FieldType::Fixed, None, Some(200))],
            },
        ),
        (
            "empty allowed set",
            V8Layout {
                name: "bad".into(),
                fields: vec![field(
                    "s",
                    0,
                    8,
                    FieldType::Shard,
                    Some(Constraint {
                        allowed: Some(vec![]),
                        ..Default::default()
                    }),
                    None,
                )],
            },
        ),
    ];
    for (why, layout) in cases {
        assert!(validate_layout(&layout).is_err(), "case should fail: {why}");
    }
}

#[test]
fn read_map_round_trips() {
    let layout = dbkey_layout();
    let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(23, 24)).unwrap();
    let id = gen.next_at(1_700_000_000_123);
    let m: HashMap<String, u128> = gen.read(&id).unwrap();
    assert_eq!(m["timestamp"], 1_700_000_000_123u128);
    assert!((1..=5).contains(&m["shard"]));
}

#[test]
fn validate_id_accepts_generated_and_rejects_corruption() {
    let layout = dbkey_layout();
    let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(25, 26)).unwrap();
    for _ in 0..1_000 {
        let id = gen.next_at(1_700_000_000_000);
        assert!(genoid::validate_id(&id, &layout), "{id}");
    }
    let id = gen.next_at(1_700_000_000_000);
    let mut b = uuid_to_bytes(&id).unwrap();
    let shard = layout.fields.iter().find(|f| f.name == "shard").unwrap();
    genoid::write_field_value(&mut b, shard, 0);
    assert!(!genoid::validate_id(&genoid::to_uuid_string(&b), &layout));
    b[6] = (b[6] & 0x0F) | 0x40;
    assert!(!genoid::validate_id(&genoid::to_uuid_string(&b), &layout));
}

#[test]
fn one_shot_batch_stalls_and_keeps_order() {
    let layout = dbkey_layout();
    let mut rng = SeededRng::new(27, 28);
    let ids = gen_structured_many_seeded_at(&layout, 70_000, 1_700_000_000_000, &mut rng);
    let mut prev: Option<(u64, u64)> = None;
    let mut ticks = HashSet::new();
    for id in &ids {
        let b = uuid_to_bytes(id).unwrap();
        let ts = read_u64(&b, &layout, "timestamp");
        let c = read_u64(&b, &layout, "counter");
        ticks.insert(ts);
        if let Some((pts, pc)) = prev {
            assert!(
                ts > pts || (ts == pts && c > pc),
                "order: {pts}/{pc} -> {ts}/{c}"
            );
        }
        prev = Some((ts, c));
    }
    assert!(ticks.len() > 1, "70k batch must exhaust a 16-bit counter");
}

#[test]
fn buffered_v8_is_unique_and_versioned() {
    let mut gen = genoid::BufferedV8::new(64);
    let mut seen = HashSet::with_capacity(100_000);
    for _ in 0..100_000 {
        let id = gen.next_id();
        let b = uuid_to_bytes(&id).unwrap();
        assert_eq!(b[6] >> 4, 0x8);
        assert_eq!(b[8] >> 6, 0b10);
        assert!(seen.insert(id));
    }
}
