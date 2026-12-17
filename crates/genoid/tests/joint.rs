//! Exactness, byte accounting, and uniformity of the joint sampler.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use genoid::{
    dbkey_layout, eventsourcing_layout, multitenant_layout, read_field_u64, uuid_to_bytes,
    Constraint, Entropy, FieldType, JointGenerator, SeededRng, StructuredGenerator, V8Field,
    V8Layout,
};

type StreamEncoder = fn(u64) -> Vec<u8>;

struct CountingEntropy<E> {
    inner: E,
    bytes: Rc<Cell<u64>>,
}

impl<E> CountingEntropy<E> {
    fn new(inner: E, bytes: Rc<Cell<u64>>) -> Self {
        Self { inner, bytes }
    }
}

impl<E: Entropy> Entropy for CountingEntropy<E> {
    fn fill(&mut self, buf: &mut [u8]) {
        self.bytes.set(self.bytes.get() + buf.len() as u64);
        self.inner.fill(buf);
    }
    fn fill_parts(&mut self, parts: &mut [&mut [u8]]) {
        let n = parts.iter().map(|p| p.len()).sum::<usize>() as u64;
        self.bytes.set(self.bytes.get() + n);
        self.inner.fill_parts(parts);
    }
}

struct ScriptedBytes {
    bytes: Vec<u8>,
    pos: usize,
}

impl ScriptedBytes {
    fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, pos: 0 }
    }
}

impl Entropy for ScriptedBytes {
    fn fill(&mut self, buf: &mut [u8]) {
        for b in buf.iter_mut() {
            *b = self.bytes[self.pos];
            self.pos += 1;
        }
    }
}

fn exact_index_stream(index: u64, prefix_bits: u32) -> Vec<u8> {
    ((index >> 1) | ((index & 1) << prefix_bits))
        .to_le_bytes()
        .to_vec()
}

fn wide_index_stream(index: u64) -> Vec<u8> {
    let mut bytes = [0u8; 16];
    bytes[8..].copy_from_slice(&index.to_le_bytes());
    bytes.to_vec()
}

fn fixed_field(name: &str, start: usize, length: usize) -> V8Field {
    V8Field {
        name: name.into(),
        start,
        length,
        ftype: FieldType::Fixed,
        constraint: None,
        value: Some(0),
    }
}

fn bounded_bijection_layout() -> V8Layout {
    V8Layout {
        name: "joint-bijection".into(),
        fields: vec![
            fixed_field("prefix", 0, 48),
            V8Field {
                name: "a".into(),
                start: 52,
                length: 4,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![1, 2, 3]),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "b".into(),
                start: 56,
                length: 4,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![4, 7, 9, 11, 15]),
                    ..Default::default()
                }),
                value: None,
            },
            fixed_field("tail", 66, 62),
        ],
    }
}

#[test]
fn joint_combined_index_decode_is_a_bijection() {
    let layout = bounded_bijection_layout();
    let f_a = layout
        .fields
        .iter()
        .find(|f| f.name == "a")
        .unwrap()
        .clone();
    let f_b = layout
        .fields
        .iter()
        .find(|f| f.name == "b")
        .unwrap()
        .clone();
    let mut seen = HashSet::new();
    for k in 0..240u64 {
        let mut gen =
            JointGenerator::new(layout.clone(), ScriptedBytes::new(exact_index_stream(k, 7)))
                .unwrap();
        let id = gen.next_at(0);
        let bytes = uuid_to_bytes(&id).unwrap();
        assert_eq!(bytes[6] >> 4, 0x8, "version nibble at k={k}");
        assert_eq!(bytes[8] >> 6, 0b10, "variant bits at k={k}");
        let a = read_field_u64(&bytes, &f_a);
        let b = read_field_u64(&bytes, &f_b);
        let filler = (bytes[7] & 0x0f) as u64;
        assert!(seen.insert((a, b, filler)), "duplicate at k={k}");
    }
    assert_eq!(seen.len(), 240);
}

#[test]
fn shipped_constrained_products_decode_bijectively() {
    let cases: [(&str, V8Layout, Vec<&str>, u64, StreamEncoder); 2] = [
        ("dbkey", dbkey_layout(), vec!["shard"], 5, |k| {
            exact_index_stream(k, 52)
        }),
        (
            "multitenant",
            multitenant_layout(),
            vec!["tenant", "region"],
            32,
            wide_index_stream,
        ),
    ];
    for (name, layout, names, product, encode) in cases {
        let fields: Vec<V8Field> = names
            .iter()
            .map(|n| layout.fields.iter().find(|f| &f.name == n).unwrap().clone())
            .collect();
        let mut seen = HashSet::new();
        for k in 0..product {
            let has_counter = layout.fields.iter().any(|f| f.ftype == FieldType::Counter);
            let mut queue = if has_counter {
                vec![0u8; 8]
            } else {
                Vec::new()
            };
            queue.extend_from_slice(&encode(k));
            let mut gen = JointGenerator::new(layout.clone(), ScriptedBytes::new(queue)).unwrap();
            let id = gen.next_at(0);
            let raw = uuid_to_bytes(&id).unwrap();
            assert_eq!(raw[6] >> 4, 0x8, "{name}: version nibble at k={k}");
            assert_eq!(raw[8] >> 6, 0b10, "{name}: variant bits at k={k}");
            let vals: Vec<u128> = fields
                .iter()
                .map(|f| genoid::get_field_value(&raw, f))
                .collect();
            assert!(seen.insert(vals), "{name}: duplicate at k={k}");
        }
        assert_eq!(seen.len() as u64, product, "{name}: product size");
    }
}

#[test]
fn joint_sampler_accounts_for_fewer_bytes() {
    let cases = [
        ("dbkey", dbkey_layout(), 6.5, 6.9),
        ("multitenant", multitenant_layout(), 13.3, 13.45),
        ("eventsourcing", eventsourcing_layout(), 12.2, 12.35),
    ];
    for (name, layout, lo, hi) in cases {
        let n = 2_000usize;
        let joint_count = Rc::new(Cell::new(0u64));
        let mut joint = JointGenerator::new(
            layout.clone(),
            CountingEntropy::new(SeededRng::new(0x1234, 0x5678), Rc::clone(&joint_count)),
        )
        .unwrap();
        for _ in 0..n {
            let _ = joint.next_at(1_700_000_000_000);
        }
        let joint_bytes = joint_count.get();
        let two_count = Rc::new(Cell::new(0u64));
        let mut two = StructuredGenerator::new(
            layout.clone(),
            CountingEntropy::new(SeededRng::new(0x1234, 0x5678), Rc::clone(&two_count)),
        )
        .unwrap();
        for _ in 0..n {
            let _ = two.next_at(1_700_000_000_000);
        }
        let two_bytes = two_count.get();
        let avg = joint_bytes as f64 / n as f64;
        let two_avg = two_bytes as f64 / n as f64;
        assert!(
            avg < two_avg,
            "{name}: joint {avg:.2} B/id, two-parent {two_avg:.2} B/id"
        );
        assert!(
            (lo..=hi).contains(&avg),
            "{name}: joint {avg:.3} B/id outside {lo}..{hi} bit-level band"
        );
        println!("{name}: joint {avg:.3} B/id, two-parent {two_avg:.2} B/id");
    }
}

#[test]
fn joint_bit_draw_beats_word_rounding_and_stays_near_entropy() {
    let cases = [
        ("dbkey", dbkey_layout(), 50.0 + 5.0f64.log2(), 8.0),
        ("multitenant", multitenant_layout(), 107.0, 16.0),
        ("eventsourcing", eventsourcing_layout(), 98.0, 16.0),
    ];
    let n = 2_000usize;
    for (name, layout, optimal_bits, word_bytes) in cases {
        let count = Rc::new(Cell::new(0u64));
        let mut gen = JointGenerator::new(
            layout,
            CountingEntropy::new(SeededRng::new(0x1234, 0x5678), Rc::clone(&count)),
        )
        .unwrap();
        for _ in 0..n {
            let _ = gen.next_at(1_700_000_000_000);
        }
        let avg = count.get() as f64 / n as f64;
        let optimal = optimal_bits / 8.0;
        assert!(
            avg < word_bytes,
            "{name}: bit draw {avg:.3} B/id did not beat word draw {word_bytes:.3} B/id"
        );
        assert!(
            avg >= optimal,
            "{name}: {avg:.3} B/id below entropy floor {optimal:.3}"
        );
        assert!(
            avg <= optimal + 0.25,
            "{name}: {avg:.3} B/id above bit-optimal expectation {optimal:.3}"
        );
        println!(
            "{name}: bit draw {avg:.3} B/id, entropy floor {optimal:.3} B/id, word draw {word_bytes:.1} B/id"
        );
    }
}

#[test]
fn joint_sampler_is_uniform_and_unique() {
    let layout = dbkey_layout();
    let shard = layout
        .fields
        .iter()
        .find(|f| f.name == "shard")
        .unwrap()
        .clone();
    let mut gen = JointGenerator::new(layout, SeededRng::new(0xDEADBEEF, 0x4F15F00D)).unwrap();
    let n = 200_000usize;
    let mut counts = [0u32; 6];
    let mut seen = HashSet::with_capacity(n);
    for _ in 0..n {
        let id = gen.next_at(1_700_000_000_000);
        assert_eq!(&id[14..15], "8", "version nibble");
        let bytes = uuid_to_bytes(&id).unwrap();
        let v = read_field_u64(&bytes, &shard);
        assert!((1..=5).contains(&v));
        counts[v as usize] += 1;
        assert!(seen.insert(id), "collision");
    }
    let expected = n as f64 / 5.0;
    let chi: f64 = counts[1..=5]
        .iter()
        .map(|&c| {
            let d = c as f64 - expected;
            d * d / expected
        })
        .sum();
    assert!(chi < 20.0, "chi={chi}");
    println!("joint dbkey shard chi2={chi:.3}, collisions=0");
}
