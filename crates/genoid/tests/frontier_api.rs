//! Frontier API test: imports only `genoid::prelude::*`.

use genoid::prelude::*;

fn frontier_layout() -> Layout {
    complete_layout(
        "frontier",
        vec![
            Field {
                name: "shard".into(),
                start: 0,
                length: 8,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![1, 2, 3]),
                    ..Default::default()
                }),
                value: None,
            },
            Field {
                name: "seq".into(),
                start: 66,
                length: 16,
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

#[test]
fn frontier_structured_generator_is_stateful() {
    let layout = frontier_layout();
    validate_layout(&layout).unwrap();
    let mut gen = StructuredIdGenerator::new(layout.clone(), OsRng).unwrap();
    assert_eq!(gen.layout(), &layout);
    let now = 1_700_000_000_000u64;
    let ids: Vec<String> = (0..4).map(|_| gen.next_at(now)).collect();
    let seqs: Vec<u128> = ids
        .iter()
        .map(|id| {
            let fields = read_structured_fields(id, &layout).unwrap();
            let shard = fields["shard"];
            assert!((1..=3).contains(&shard));
            fields["seq"]
        })
        .collect();
    for pair in seqs.windows(2) {
        assert_eq!(pair[1], pair[0] + 1, "counter must advance across calls");
    }
}

#[test]
fn frontier_sample_layout_and_plain_uuid() {
    let layout = sample_layout();
    validate_layout(&layout).unwrap();
    let mut gen = StructuredIdGenerator::new(layout.clone(), OsRng).unwrap();
    let id = gen.next_id();
    assert_eq!(id.len(), 36);
    let fields = read_structured_fields(&id, &layout).unwrap();
    assert!((1..=5).contains(&fields["shard"]));

    let plain = generate_uuid();
    assert_eq!(plain.len(), 36);
    assert_eq!(&plain[14..15], "8");
    assert!(matches!(&plain[19..20], "8" | "9" | "a" | "b"));
}

#[test]
fn frontier_relational_generator_is_stateful_and_verifies() {
    use genoid::prelude::relational::*;
    use genoid::prelude::security::{seal, verify};
    let base = complete_layout(
        "rel-front",
        vec![
            Field {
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
            Field {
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
            Field {
                name: "tag".into(),
                start: 8,
                length: 32,
                ftype: FieldType::Mac,
                constraint: None,
                value: None,
            },
            Field {
                name: "seq".into(),
                start: 66,
                length: 16,
                ftype: FieldType::Counter,
                constraint: Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
        ],
    );
    let relation = Relation {
        name: "pair".into(),
        fields: vec!["a".into(), "b".into()],
        allowed: vec![vec![1, 4], vec![2, 7], vec![3, 9], vec![1, 11]],
    };
    let rel = RelationalLayout::new(base, vec![relation]).unwrap();
    let mut gen = RelationalIdGenerator::new(rel, OsRng).unwrap();
    let ids = gen.next_ids_at(3, 1_700_000_000_000).unwrap();
    assert_eq!(ids.len(), 3);
    let mut seqs = Vec::new();
    let allowed: &[&[u64]] = &[&[1, 4], &[2, 7], &[3, 9], &[1, 11]];
    for id in &ids {
        verify_relational_id(id, gen.layout()).unwrap();
        let fields = read_structured_fields(id, &gen.layout().base).unwrap();
        let pair = [fields["a"] as u64, fields["b"] as u64];
        assert!(allowed.iter().any(|t| *t == pair));
        seqs.push(fields["seq"]);
    }
    for pair in seqs.windows(2) {
        assert_eq!(pair[1], pair[0] + 1, "relational counter must advance");
    }
    let one = gen.next_id().unwrap();
    verify_relational_id(&one, gen.layout()).unwrap();
    assert_eq!(gen.next_ids(2).unwrap().len(), 2);

    let key = [7u8; 32];
    let sealed = seal(&ids[0], &gen.layout().base, &key).unwrap();
    assert!(verify(&sealed, &gen.layout().base, &key).unwrap());
    verify_relational_id_sealed(&sealed, gen.layout(), &key).unwrap();
}

#[test]
fn frontier_security_seal_verify_mask_unmask() {
    use genoid::prelude::security::*;
    let layout = complete_layout(
        "secure-front",
        vec![
            Field {
                name: "secret".into(),
                start: 0,
                length: 32,
                ftype: FieldType::Encrypted,
                constraint: None,
                value: None,
            },
            Field {
                name: "tag".into(),
                start: 66,
                length: 32,
                ftype: FieldType::Mac,
                constraint: None,
                value: None,
            },
        ],
    );
    let mut gen = StructuredIdGenerator::new(layout.clone(), OsRng).unwrap();
    let id = gen.next_id();
    let key = [9u8; 32];
    let sealed = seal(&id, &layout, &key).unwrap();
    assert!(verify(&sealed, &layout, &key).unwrap());
    let masked = mask(&id, &layout, &key).unwrap();
    let back = unmask(&masked, &layout, &key).unwrap();
    assert_eq!(back, id);
}

#[test]
fn frontier_distributed_allocator_and_lease() {
    use genoid::prelude::distributed::*;
    let layout = sample_layout();
    let path = std::env::temp_dir().join(format!("genoid-frontier-{}.state", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let store = FileStore::new(&path);
    let allocator = LocalCounterAllocator::new(&layout, store).unwrap();
    let mut gen =
        DistributedGenerator::new(layout.clone(), "node-a", allocator, OsRng, 16, 60_000).unwrap();
    let id = gen.next_id_at(1_700_000_000_000).unwrap();
    assert_eq!(id.len(), 36);
    assert_eq!(&id[14..15], "8");
    let lease: &Lease = gen.lease().expect("lease allocated");
    assert!(lease.end_exclusive > lease.start);
    assert_eq!(gen.leases().len(), 1);
    let ts: HybridTimestamp = gen.hybrid_now();
    assert!(ts.physical_ms > 0);
    drop(gen);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn frontier_planner_orders_from_trace() {
    use genoid::prelude::planner::*;
    let fields = vec![
        FieldSpec {
            name: "timestamp".into(),
            role: Role::Timestamp,
            cardinality: 0,
            width: None,
            weight: 0,
        },
        FieldSpec {
            name: "tenant".into(),
            role: Role::Lookup,
            cardinality: 8,
            width: None,
            weight: 0,
        },
        FieldSpec {
            name: "region".into(),
            role: Role::Lookup,
            cardinality: 4,
            width: None,
            weight: 0,
        },
        FieldSpec {
            name: "counter".into(),
            role: Role::Counter,
            cardinality: 0,
            width: None,
            weight: 0,
        },
    ];
    let queries = vec![
        Query {
            field: "tenant".into(),
            count: 8_000,
            kind: QueryKind::Point,
        },
        Query {
            field: "region".into(),
            count: 1_500,
            kind: QueryKind::Range,
        },
    ];
    let planned = plan_from_trace("planned", fields, &queries, 2_000_000, 0.01).unwrap();
    validate_layout(&planned.layout).unwrap();
    let order = &planned.report.order;
    let tenant = order.iter().position(|n| n == "tenant").unwrap();
    let region = order.iter().position(|n| n == "region").unwrap();
    assert!(tenant < region, "hot tenant must precede region: {order:?}");
    assert_eq!(order.first().map(String::as_str), Some("timestamp"));
    assert_eq!(order.last().map(String::as_str), Some("counter"));
}

#[test]
fn general_names_are_at_the_rust_root() {
    let layout: genoid::Layout = genoid::sample_layout();
    let mut gen = genoid::StructuredIdGenerator::new(layout.clone(), genoid::OsRng).unwrap();
    let id = gen.next_id();
    let fields = genoid::read_structured_fields(&id, &layout).unwrap();
    assert!((1..=5).contains(&fields["shard"]));
    assert_eq!(genoid::generate_uuid().len(), 36);
    let relation: genoid::Relation = genoid::V8Relation {
        name: "r".into(),
        fields: vec!["shard".into()],
        allowed: vec![vec![1]],
    };
    assert_eq!(relation.fields.len(), 1);
    let field: genoid::Field = layout.fields[0].clone();
    assert_eq!(field.start, 0);
}
