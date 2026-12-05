//! Distributed leased-generator tests: multi-node uniqueness, clock skew,
//! restart safety, lease fencing, expiry, and durable stores.

use std::collections::HashSet;
use std::sync::Arc;

use genoid::{
    complete_layout, dbkey_layout, read_field_u64, uuid_to_bytes, validate_id, Constraint,
    CounterAllocator, DistributedGenerator, FieldType, FileStore, HybridLogicalClock,
    HybridTimestamp, InMemoryCounterAllocator, MemoryStore, SeededRng, V8Field, V8Layout,
};

fn allocator(layout: &V8Layout) -> Arc<InMemoryCounterAllocator<MemoryStore>> {
    Arc::new(InMemoryCounterAllocator::new(layout, MemoryStore::new()).unwrap())
}

fn generator(
    layout: &V8Layout,
    node: &str,
    alloc: Arc<InMemoryCounterAllocator<MemoryStore>>,
    seed: u64,
) -> DistributedGenerator<SeededRng, Arc<InMemoryCounterAllocator<MemoryStore>>> {
    DistributedGenerator::new(
        layout.clone(),
        node,
        alloc,
        SeededRng::new(seed as u32, (seed >> 32) as u32 ^ 0x9e37),
        4,
        10_000,
    )
    .unwrap()
}

fn parts(layout: &V8Layout, id: &str) -> (u64, u64) {
    let b = uuid_to_bytes(id).unwrap();
    let ts = layout
        .fields
        .iter()
        .find(|f| f.name == "timestamp")
        .unwrap();
    let c = layout.fields.iter().find(|f| f.name == "counter").unwrap();
    (read_field_u64(&b, ts), read_field_u64(&b, c))
}

#[test]
fn hlc_never_goes_backwards_and_observes_remote() {
    let mut clock = HybridLogicalClock::new(7);
    let a = clock.tick(100);
    assert_eq!((a.physical_ms, a.logical), (100, 0));
    let b = clock.tick(50);
    assert_eq!((b.physical_ms, b.logical), (100, 1));
    let remote = HybridTimestamp {
        physical_ms: 105,
        logical: 9,
        node_id: 3,
    };
    let c = clock.observe(&remote, 90);
    assert_eq!((c.physical_ms, c.logical), (105, 10));
    let d = clock.tick(105);
    assert_eq!((d.physical_ms, d.logical), (105, 11));
    assert!(a < b && b < c && c < d);
}

#[test]
fn allocator_grants_disjoint_blocks_and_fences_stale_leases() {
    let layout = dbkey_layout();
    let alloc = allocator(&layout);
    let a = alloc.acquire("a", 1000, 1000, 10, 50).unwrap();
    assert_eq!(a.start, 0);
    assert_eq!(a.end_exclusive, 10);
    assert!(alloc.validate(&a, 1049).unwrap());

    // Concurrent nodes receive disjoint blocks; neither invalidates the other.
    let b = alloc.acquire("b", 1000, 1000, 10, 50).unwrap();
    assert_eq!(b.start, 10);
    assert!(b.epoch > a.epoch);
    assert!(alloc.validate(&a, 1000).unwrap());
    assert!(alloc.validate(&b, 1000).unwrap());

    let renewed = alloc.renew(&a, 1040, 50).unwrap();
    assert_eq!(renewed.expires_at_ms, 1090);
    assert!(alloc.validate(&renewed, 1055).unwrap());
    assert!(!alloc.validate(&b, 1055).unwrap(), "b expired at 1050");

    // After b expires, d gets the next disjoint block. a is still valid.
    let d = alloc.acquire("d", 1000, 1060, 10, 50).unwrap();
    assert_eq!(d.start, 20);
    assert!(alloc.validate(&renewed, 1060).unwrap());
    assert!(!alloc.validate(&b, 1060).unwrap());

    // Once a expires, renewing the old lease fails and reacquisition fences it.
    assert_eq!(
        alloc.renew(&renewed, 1091, 50).unwrap_err(),
        genoid::AllocError::Expired
    );
    let a2 = alloc.acquire("a", 1000, 1092, 10, 50).unwrap();
    assert_eq!(a2.start, 30);
    assert!(!alloc.validate(&renewed, 1092).unwrap());

    alloc.release(&d).unwrap();
    let c = alloc.acquire("c", 1000, 1093, 10, 50).unwrap();
    assert_eq!(c.start, 40);
}

#[test]
fn three_nodes_are_unique_and_each_stream_is_monotonic() {
    let layout = dbkey_layout();
    let alloc = allocator(&layout);
    let mut gens: Vec<_> = (0..3)
        .map(|i| generator(&layout, &format!("n{i}"), alloc.clone(), 0x1234 + i))
        .collect();
    let mut seen = HashSet::new();
    let mut prev: Vec<Option<(u64, u64)>> = vec![None; 3];
    // Interleave skewed clocks, including backward jumps per node.
    let clocks: [&[u64]; 3] = [
        &[1000, 1001, 999, 1002, 1002, 1003],
        &[900, 1100, 950, 1101, 1102, 1103],
        &[2000, 1500, 2001, 2002, 1999, 2003],
    ];
    for step_clocks in clocks[0].iter().zip(clocks[1].iter()).zip(clocks[2].iter()) {
        let step = [step_clocks.0 .0, step_clocks.0 .1, step_clocks.1];
        for node in 0..3 {
            let id = gens[node].next_id_at(*step[node]).unwrap();
            assert!(validate_id(&id, &layout), "{id}");
            assert!(seen.insert(id.clone()), "duplicate {id}");
            let cur = parts(&layout, &id);
            if let Some(p) = prev[node] {
                assert!(
                    cur.0 > p.0 || (cur.0 == p.0 && cur.1 > p.1),
                    "node {node} went backwards: {p:?} -> {cur:?}"
                );
            }
            prev[node] = Some(cur);
        }
    }
    assert_eq!(seen.len(), 18);
}

#[test]
fn stale_generator_is_fenced_after_expiry() {
    let layout = dbkey_layout();
    let alloc = allocator(&layout);
    let mut a = DistributedGenerator::new(
        layout.clone(),
        "a",
        alloc.clone(),
        SeededRng::new(1, 2),
        3,
        5,
    )
    .unwrap();
    let first = a.next_id_at(1000).unwrap();
    assert!(validate_id(&first, &layout));
    let old_lease = a.lease().unwrap().clone();
    let b = alloc.acquire("b", 1006, 1006, 10, 50).unwrap();
    assert!(b.epoch > old_lease.epoch);
    assert!(!alloc.validate(&old_lease, 1006).unwrap());

    // The stale generator reacquires a fresh disjoint block instead of
    // emitting from its expired lease.
    let recovered = a.next_id_at(1006).unwrap();
    assert!(validate_id(&recovered, &layout));
    assert!(a.lease().unwrap().epoch > b.epoch);
    assert_ne!(recovered, first);
}

#[test]
fn restart_from_snapshot_never_reuses_a_block() {
    let layout = dbkey_layout();
    let store = Arc::new(MemoryStore::new());
    let alloc1 = Arc::new(InMemoryCounterAllocator::new(&layout, store.clone()).unwrap());
    let mut before = DistributedGenerator::new(
        layout.clone(),
        "node-1",
        alloc1,
        SeededRng::new(77, 0x9e37),
        4,
        10_000,
    )
    .unwrap();
    let mut old_ids = Vec::new();
    for _ in 0..3 {
        old_ids.push(before.next_id_at(5000).unwrap());
    }
    let old_end = before.lease().unwrap().end_exclusive;

    // Simulate a crash: only the durable bytes survive.
    let snapshot = store.snapshot();
    drop(before);
    let alloc2 = Arc::new(
        InMemoryCounterAllocator::new(&layout, MemoryStore::from_snapshot(snapshot)).unwrap(),
    );
    let mut after = DistributedGenerator::new(
        layout.clone(),
        "node-1",
        alloc2,
        SeededRng::new(78, 0x9e37),
        4,
        10_000,
    )
    .unwrap();
    let first = after.next_id_at(5000).unwrap();
    assert!(!old_ids.contains(&first));
    assert!(parts(&layout, &first).1 as u128 >= old_end);
    assert_eq!(after.lease().unwrap().start, old_end);
}

#[test]
fn file_store_survives_reopening_the_allocator() {
    let layout = dbkey_layout();
    let dir = std::env::temp_dir().join(format!("genoid-dist-{}", std::process::id()));
    let path = dir.join("alloc.bin");
    let _ = std::fs::remove_dir_all(&dir);
    let first = {
        let alloc = InMemoryCounterAllocator::new(&layout, FileStore::new(path.clone())).unwrap();
        let mut g = DistributedGenerator::new(
            layout.clone(),
            "file-node",
            Arc::new(alloc),
            SeededRng::new(5, 6),
            10,
            10_000,
        )
        .unwrap();
        let id = g.next_id_at(7000).unwrap();
        let end = g.lease().unwrap().end_exclusive;
        (id, end)
    };
    let alloc2 = InMemoryCounterAllocator::new(&layout, FileStore::new(path.clone())).unwrap();
    let lease = alloc2.acquire("file-node", 7000, 7000, 10, 10_000).unwrap();
    assert_eq!(lease.start, first.1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tick_exhaustion_advances_the_tick_instead_of_wrapping() {
    let layout = complete_layout(
        "tiny-counter",
        vec![
            V8Field {
                name: "timestamp".into(),
                start: 0,
                length: 48,
                ftype: FieldType::TimestampMs,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "counter".into(),
                start: 66,
                length: 4,
                ftype: FieldType::Counter,
                constraint: Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
        ],
    );
    let alloc = allocator(&layout);
    let mut g = DistributedGenerator::new(
        layout.clone(),
        "tiny",
        alloc,
        SeededRng::new(9, 10),
        100,
        10_000,
    )
    .unwrap();
    let mut prev: Option<(u64, u64)> = None;
    let mut ticks = HashSet::new();
    for _ in 0..20 {
        let id = g.next_id_at(3000).unwrap();
        assert!(validate_id(&id, &layout));
        let cur = parts(&layout, &id);
        ticks.insert(cur.0);
        if let Some(p) = prev {
            assert!(cur.0 > p.0 || (cur.0 == p.0 && cur.1 > p.1));
            if cur.0 > p.0 {
                assert_eq!(cur.1, 0);
            }
        }
        prev = Some(cur);
    }
    assert!(ticks.len() > 1);
}

#[test]
fn corrupt_persisted_state_is_rejected() {
    let layout = dbkey_layout();
    let store = MemoryStore::from_snapshot(Some(vec![1, 2, 3]));
    assert!(InMemoryCounterAllocator::new(&layout, store).is_err());
}

fn multi_layout() -> V8Layout {
    complete_layout(
        "two-counters",
        vec![
            V8Field {
                name: "timestamp".into(),
                start: 0,
                length: 48,
                ftype: FieldType::TimestampMs,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "c1".into(),
                start: 52,
                length: 8,
                ftype: FieldType::Counter,
                constraint: Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "c2".into(),
                start: 66,
                length: 12,
                ftype: FieldType::Counter,
                constraint: Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

fn triple(layout: &V8Layout, id: &str) -> (u64, u64, u64) {
    let b = uuid_to_bytes(id).unwrap();
    let get =
        |name: &str| read_field_u64(&b, layout.fields.iter().find(|f| f.name == name).unwrap());
    (get("timestamp"), get("c1"), get("c2"))
}

#[test]
fn two_counter_layout_is_supported() {
    let layout = multi_layout();
    let alloc = allocator(&layout);
    assert_eq!(alloc.dimensions(), vec!["c1".to_string(), "c2".to_string()]);
    // Dimensionless acquire is ambiguous for a multi-counter layout.
    assert!(alloc.acquire("x", 1000, 1000, 4, 100).is_err());

    let mut gens: Vec<_> = (0..2)
        .map(|i| {
            DistributedGenerator::new(
                layout.clone(),
                format!("m{i}"),
                alloc.clone(),
                SeededRng::new(90 + i, 91),
                3,
                10_000,
            )
            .unwrap()
        })
        .collect();
    let clocks: [&[u64]; 2] = [&[1000, 1000, 1001, 1001], &[1000, 999, 1001, 1002]];
    let mut seen = HashSet::new();
    let mut prev: Vec<Option<(u64, u64, u64)>> = vec![None; 2];
    for step in clocks[0].iter().zip(clocks[1].iter()) {
        let step = [*step.0, *step.1];
        for node in 0..2 {
            let id = gens[node].next_id_at(step[node]).unwrap();
            assert!(validate_id(&id, &layout), "{id}");
            assert!(seen.insert(id.clone()));
            let cur = triple(&layout, &id);
            if let Some(p) = prev[node] {
                assert!(cur > p, "node {node} went backwards: {p:?} -> {cur:?}");
            }
            prev[node] = Some(cur);
            // Both leases must be aligned to the emitted tick.
            for lease in gens[node].leases() {
                assert_eq!(lease.as_ref().unwrap().tick, cur.0);
            }
        }
    }
    assert_eq!(seen.len(), 8);
    assert_eq!(gens[0].counters().len(), 2);
}

#[test]
fn multi_counter_restart_never_reuses_either_dimension() {
    let layout = multi_layout();
    let store = Arc::new(MemoryStore::new());
    let alloc1 = Arc::new(InMemoryCounterAllocator::new(&layout, store.clone()).unwrap());
    let mut before = DistributedGenerator::new(
        layout.clone(),
        "multi-node",
        alloc1,
        SeededRng::new(95, 96),
        10,
        10_000,
    )
    .unwrap();
    let mut old = Vec::new();
    for _ in 0..3 {
        old.push(before.next_id_at(4000).unwrap());
    }
    let old_ends: Vec<u128> = before
        .leases()
        .iter()
        .map(|l| l.as_ref().unwrap().end_exclusive)
        .collect();

    let snapshot = store.snapshot();
    drop(before);
    let alloc2 = Arc::new(
        InMemoryCounterAllocator::new(&layout, MemoryStore::from_snapshot(snapshot)).unwrap(),
    );
    let mut after = DistributedGenerator::new(
        layout.clone(),
        "multi-node",
        alloc2,
        SeededRng::new(97, 98),
        10,
        10_000,
    )
    .unwrap();
    let first = after.next_id_at(4000).unwrap();
    assert!(!old.contains(&first));
    let (_, c1, c2) = triple(&layout, &first);
    assert!(
        c1 as u128 >= old_ends[0],
        "c1 reused: {c1} < {:?}",
        old_ends[0]
    );
    assert!(
        c2 as u128 >= old_ends[1],
        "c2 reused: {c2} < {:?}",
        old_ends[1]
    );
}
