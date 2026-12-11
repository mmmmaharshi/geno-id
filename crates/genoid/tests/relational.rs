//! Relational-layout conformance: uniformity, integrity, validation.

use genoid::{
    complete_layout, gen_relational_sealed, gen_relational_single, read_field_u64, to_uuid_string,
    uuid_to_bytes, verify_relational, verify_relational_sealed, Constraint, FieldType,
    RelationalLayout, V8Field, V8Relation,
};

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
