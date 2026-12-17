//! Exactness, byte accounting, and uniformity of the joint sampler.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use genoid::{
    bounded_u64, complete_layout, dbkey_layout, eventsourcing_layout, multitenant_layout,
    read_field_u64, uuid_to_bytes, Constraint, Entropy, FieldType, JointGenerator, SeededRng,
    StructuredGenerator, V8Field, V8Layout,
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

fn small_layout() -> V8Layout {
    complete_layout(
        "joint-small",
        vec![
            V8Field {
                name: "a".into(),
                start: 0,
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
                start: 4,
                length: 4,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![4, 7, 9, 11, 15]),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

#[test]
fn joint_constrained_decode_is_a_bijection() {
    let layout = small_layout();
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
    for j in 0..15u64 {
        let mut queue = word_for(15, j).to_le_bytes().to_vec();
        queue.extend_from_slice(&[0u8; 16]);
        let mut gen = JointGenerator::new(layout.clone(), ScriptedBytes::new(queue)).unwrap();
        let id = gen.next_at(0);
        let bytes = uuid_to_bytes(&id).unwrap();
        let a = read_field_u64(&bytes, &f_a);
        let b = read_field_u64(&bytes, &f_b);
        assert!(seen.insert((a, b)), "duplicate pair at j={j}");
    }
    assert_eq!(seen.len(), 15);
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
        assert!(
            joint_bytes < two_bytes,
            "{name}: joint {joint_bytes} !< two-parent {two_bytes}"
        );
        println!(
            "{name}: joint {:.2} B/id, two-parent {:.2} B/id",
            joint_bytes as f64 / n as f64,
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
