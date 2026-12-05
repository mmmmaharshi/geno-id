//! Registry and migration-planner tests.

use genoid::{
    layout_id, layout_id_hex, plan_migration, Constraint, FieldType, LayoutRegistry,
    MigrationStatus, V8Field, V8Layout,
};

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

fn layout(name: &str, fields: Vec<V8Field>) -> V8Layout {
    V8Layout {
        name: name.into(),
        fields,
    }
}

fn ts() -> V8Field {
    field("timestamp", 0, 48, FieldType::TimestampMs, None, None)
}

fn shard(name: &str, constraint: Option<Constraint>) -> V8Field {
    field(name, 52, 8, FieldType::Shard, constraint, None)
}

fn counter() -> V8Field {
    field(
        "counter",
        66,
        16,
        FieldType::Counter,
        Some(Constraint {
            monotonic: true,
            ..Default::default()
        }),
        None,
    )
}

fn allowed(values: Vec<u64>) -> Constraint {
    Constraint {
        allowed: Some(values),
        ..Default::default()
    }
}

fn range(min: u64, max: u64) -> Constraint {
    Constraint {
        min: Some(min),
        max: Some(max),
        ..Default::default()
    }
}

fn base(name: &str) -> V8Layout {
    layout(
        name,
        vec![
            ts(),
            shard("shard", Some(allowed(vec![1, 2, 3, 4, 5]))),
            counter(),
        ],
    )
}

#[test]
fn fingerprint_is_stable_and_sensitive() {
    let a = base("dbkey");
    assert_eq!(layout_id(&a), layout_id(&a.clone()));
    let hex = layout_id_hex(&a);
    assert_eq!(hex.len(), 32);
    assert!(hex
        .chars()
        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));

    let mut moved = a.clone();
    moved.fields[1].start = 53;
    assert_ne!(layout_id(&a), layout_id(&moved), "offset must matter");

    let mut narrowed = a.clone();
    narrowed.fields[1].constraint = Some(allowed(vec![1, 2, 3, 4]));
    assert_ne!(
        layout_id(&a),
        layout_id(&narrowed),
        "constraint must matter"
    );

    let mut renamed = a.clone();
    renamed.name = "other".into();
    assert_ne!(
        layout_id(&a),
        layout_id(&renamed),
        "layout name must matter"
    );

    let mut field_renamed = a.clone();
    field_renamed.fields[1].name = "partition".into();
    assert_ne!(
        layout_id(&a),
        layout_id(&field_renamed),
        "field name must matter"
    );
}

#[test]
fn registry_rejects_name_collision_and_is_idempotent() {
    let mut reg = LayoutRegistry::new();
    assert!(reg.is_empty());
    let a = base("dbkey");
    let id = reg.register(a.clone()).unwrap();
    assert_eq!(reg.len(), 1);
    assert_eq!(
        reg.register(a.clone()).unwrap(),
        id,
        "same layout is idempotent"
    );
    assert_eq!(reg.id_of("dbkey"), Some(id));
    assert_eq!(reg.get_by_id(&id).unwrap().name, "dbkey");
    assert_eq!(reg.get_by_name("dbkey").unwrap().fields.len(), 3);

    let mut different = a;
    different.fields[1].start = 53;
    let err = reg.register(different).unwrap_err();
    assert!(err.contains("different fingerprint"), "{err}");
    assert_eq!(reg.len(), 1);
}

#[test]
fn identical_layouts_are_identical() {
    let a = base("dbkey");
    let plan = plan_migration(&a, &a);
    assert_eq!(plan.status, MigrationStatus::Identical);
    assert!(plan.field_map.is_empty());
}

#[test]
fn rename_is_read_compatible_with_a_mapping() {
    let from = base("v1");
    let to = layout(
        "v2",
        vec![
            ts(),
            shard("partition", Some(allowed(vec![1, 2, 3, 4, 5]))),
            counter(),
        ],
    );
    let plan = plan_migration(&from, &to);
    assert_eq!(
        plan.status,
        MigrationStatus::ReadCompatible,
        "{}",
        plan.reason
    );
    assert!(plan.field_map.contains(&genoid::FieldMap {
        from: "shard".into(),
        to: "partition".into(),
    }));
}

#[test]
fn widened_constraint_is_compatible_and_narrowed_is_not() {
    let from = layout("v1", vec![shard("shard", Some(range(10, 20)))]);
    let wider = layout("v2", vec![shard("shard", Some(range(10, 30)))]);
    let narrower = layout("v3", vec![shard("shard", Some(range(10, 15)))]);
    assert_eq!(
        plan_migration(&from, &wider).status,
        MigrationStatus::ReadCompatible
    );
    assert_eq!(
        plan_migration(&from, &narrower).status,
        MigrationStatus::Incompatible
    );
}

#[test]
fn unconstrained_to_constrained_is_incompatible() {
    let from = layout("v1", vec![shard("shard", None)]);
    let to = layout("v2", vec![shard("shard", Some(allowed(vec![1, 2])))]);
    assert_eq!(
        plan_migration(&from, &to).status,
        MigrationStatus::Incompatible
    );
}

#[test]
fn moved_field_is_incompatible() {
    let from = layout("v1", vec![shard("shard", Some(allowed(vec![1, 2])))]);
    let to = layout("v2", vec![shard("shard", Some(allowed(vec![1, 2])))]);
    let mut moved = to;
    moved.fields[0].start = 53;
    assert_eq!(
        plan_migration(&from, &moved).status,
        MigrationStatus::Incompatible
    );
}

#[test]
fn removed_field_is_ignored_and_new_field_is_not() {
    let from = layout(
        "v1",
        vec![
            ts(),
            shard("shard", Some(allowed(vec![1, 2]))),
            field("extra", 100, 4, FieldType::Random, None, None),
        ],
    );
    let to = layout("v2", vec![ts(), shard("shard", Some(allowed(vec![1, 2])))]);
    assert_eq!(
        plan_migration(&from, &to).status,
        MigrationStatus::ReadCompatible
    );
    assert_eq!(
        plan_migration(&to, &from).status,
        MigrationStatus::Incompatible
    );
}

#[test]
fn fixed_value_change_is_incompatible() {
    let from = layout(
        "v1",
        vec![field("kind", 12, 4, FieldType::Fixed, None, Some(9))],
    );
    let same = layout(
        "v2",
        vec![field("kind", 12, 4, FieldType::Fixed, None, Some(9))],
    );
    let changed = layout(
        "v3",
        vec![field("kind", 12, 4, FieldType::Fixed, None, Some(8))],
    );
    assert_eq!(
        plan_migration(&from, &same).status,
        MigrationStatus::ReadCompatible
    );
    assert_eq!(
        plan_migration(&from, &changed).status,
        MigrationStatus::Incompatible
    );
}
