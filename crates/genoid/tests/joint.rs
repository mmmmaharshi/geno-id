//! Exactness, byte accounting, and uniformity of the joint sampler.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use genoid::{
    bounded_u64, dbkey_layout, eventsourcing_layout, multitenant_layout, read_field_u64,
    uuid_to_bytes, Constraint, Entropy, FieldType, JointGenerator, SeededRng, StructuredGenerator,
    V8Field, V8Layout,
};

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

fn word_for(n: u64, j: u64) -> u64 {
    assert!(n > 1 && j < n);
    let lo = ((j as u128) << 64).div_ceil(n as u128);
    let hi = (((j as u128) + 1) << 64).div_ceil(n as u128);
    let threshold = n.wrapping_neg() % n;
    for x in lo..hi {
        let m = x * (n as u128);
        if ((m >> 64) as u64) == j && (m as u64) >= threshold {
            let word = x as u64;
            let mut probe = ScriptedBytes::new(word.to_le_bytes().to_vec());
            assert_eq!(bounded_u64(&mut probe, n), j);
            return word;
        }
    }
    panic!("no word for n={n} j={j}");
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
        let word = word_for(240, k);
        let mut gen = JointGenerator::new(
            layout.clone(),
            ScriptedBytes::new(word.to_le_bytes().to_vec()),
        )
        .unwrap();
        let id = gen.next_at(0);
        let bytes = uuid_to_bytes(&id).unwrap();
        let a = read_field_u64(&bytes, &f_a);
        let b = read_field_u64(&bytes, &f_b);
        let filler = (bytes[7] & 0x0f) as u64;
        assert!(seen.insert((a, b, filler)), "duplicate at k={k}");
    }
    assert_eq!(seen.len(), 240);
}

#[test]
fn shipped_constrained_products_decode_bijectively() {
    let cases = [
        ("dbkey", dbkey_layout(), vec!["shard"], 5u128, 50u32),
        (
            "multitenant",
            multitenant_layout(),
            vec!["tenant", "region"],
            32u128,
            102u32,
        ),
    ];
    for (name, layout, names, product, filler_bits) in cases {
        let fields: Vec<V8Field> = names
            .iter()
            .map(|n| layout.fields.iter().find(|f| &f.name == n).unwrap().clone())
            .collect();
        let domain = product << filler_bits;
        let mut seen = HashSet::new();
        for k in 0..product {
            let bytes = if domain <= u64::MAX as u128 {
                word_for(domain as u64, k as u64).to_le_bytes().to_vec()
            } else {
                let mut b = [0u8; 16];
                b[..8].copy_from_slice(&(k as u64).to_le_bytes());
                b.to_vec()
            };
            let has_counter = layout.fields.iter().any(|f| f.ftype == FieldType::Counter);
            let mut queue = if has_counter {
                vec![0u8; 8]
            } else {
                Vec::new()
            };
            queue.extend_from_slice(&bytes);
            let mut gen = JointGenerator::new(layout.clone(), ScriptedBytes::new(queue)).unwrap();
            let id = gen.next_at(0);
            let raw = uuid_to_bytes(&id).unwrap();
            let vals: Vec<u128> = fields
                .iter()
                .map(|f| genoid::get_field_value(&raw, f))
                .collect();
            assert!(seen.insert(vals), "{name}: duplicate at k={k}");
        }
        assert_eq!(seen.len() as u128, product, "{name}: product size");
    }
}

#[test]
fn joint_sampler_accounts_for_fewer_bytes() {
    let cases = [
        ("dbkey", dbkey_layout()),
        ("multitenant", multitenant_layout()),
        ("eventsourcing", eventsourcing_layout()),
    ];
    for (name, layout) in cases {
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
        if name != "dbkey" {
            assert!(avg <= 16.1, "{name}: joint {avg:.2} B/id above 16");
        } else {
            assert!(
                (7.9..9.0).contains(&avg),
                "{name}: joint {avg:.2} B/id outside 8-byte draw band"
            );
        }
        println!(
            "{name}: joint {avg:.2} B/id, two-parent {:.2} B/id",
            two_bytes as f64 / n as f64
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
