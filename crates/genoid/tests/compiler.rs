//! Compiler IR, interpreter, and workload-allocation tests.

use std::collections::HashSet;

use genoid::{
    complete_layout, conformance_layout, dbkey_layout, generate_rust, multitenant_layout,
    plan_from_trace, plan_from_trace_cost, plan_layout, plan_layout_with_cost, read_field_u64,
    required_residual, uuid_to_bytes, validate_id, Constraint, CostModel, FieldSpec, FieldType,
    FillPlan, Interpreter, Query, QueryKind, Role, SeededRng, Trace, TraceQuery, V8Field, Workload,
};

fn spec(name: &str, role: Role, cardinality: u64, weight: u64) -> FieldSpec {
    FieldSpec {
        name: name.into(),
        role,
        cardinality,
        width: None,
        weight,
    }
}

#[test]
fn required_residual_is_a_conservative_birthday_bound() {
    assert_eq!(required_residual(1, 0.01), 0);
    assert_eq!(required_residual(0, 0.01), 0);
    assert_eq!(required_residual(2_000_000, 0.0), 0);
    assert_eq!(required_residual(2, 0.5), 1);
    assert_eq!(required_residual(2_000_000, 0.01), 48);
    assert!(required_residual(1_000_000_000, 0.01) > required_residual(2_000_000, 0.01));
    for &n in &[2u64, 3, 10, 100, 10_000] {
        for &tau in &[0.001, 0.01, 0.5, 0.9] {
            let r = required_residual(n, tau);
            let space = 2f64.powi(r as i32);
            let mut no_collision = 1.0f64;
            for i in 0..n {
                no_collision *= 1.0 - (i as f64) / space;
            }
            let p = 1.0 - no_collision;
            assert!(p <= tau + 1e-12, "n={n} tau={tau} r={r} p={p}");
        }
    }
}

fn tenant_workload() -> Workload {
    Workload {
        fields: vec![
            spec("timestamp", Role::Timestamp, 0, 0),
            spec("tenant", Role::Lookup, 8, 7987),
            spec("region", Role::Lookup, 4, 1530),
            spec("counter", Role::Counter, 0, 0),
        ],
        n_ids: 200_000,
        collision_tau: 0.01,
    }
}

#[test]
fn tenant_heavy_plan_is_tenant_first_and_skips_forced_bits() {
    let planned = plan_layout("tenant_heavy", &tenant_workload()).unwrap();
    assert_eq!(
        planned.report.order,
        vec!["timestamp", "tenant", "region", "counter"]
    );
    let f = |name: &str| {
        planned
            .layout
            .fields
            .iter()
            .find(|f| f.name == name)
            .unwrap()
    };
    assert_eq!(f("timestamp").start, 0);
    assert_eq!(f("timestamp").length, 48);
    assert_eq!(f("tenant").start, 52);
    assert_eq!(f("tenant").length, 3);
    assert_eq!(f("region").start, 55);
    assert_eq!(f("region").length, 2);
    assert_eq!(f("counter").start, 66);
    assert_eq!(f("counter").length, 16);
    for field in &planned.layout.fields {
        for bit in [48usize, 49, 50, 51, 64, 65] {
            assert!(
                !(field.start <= bit && bit < field.start + field.length),
                "{} covers forced bit {}",
                field.name,
                bit
            );
        }
    }
}

#[test]
fn smith_order_uses_weight_per_bit() {
    let workload = Workload {
        fields: vec![
            spec("a", Role::Lookup, 16, 12),
            spec("b", Role::Lookup, 4, 10),
        ],
        n_ids: 1_000,
        collision_tau: 0.01,
    };
    let planned = plan_layout("smith", &workload).unwrap();
    assert_eq!(planned.report.order, vec!["b", "a"]);
    assert_eq!(
        planned.report.widths,
        vec![("a".into(), 4), ("b".into(), 2)]
    );
}

#[test]
fn over_budget_is_rejected() {
    let workload = Workload {
        fields: vec![
            spec("timestamp", Role::Timestamp, 0, 0),
            spec("c1", Role::Counter, 0, 0),
            spec("c2", Role::Counter, 0, 0),
            spec("c3", Role::Counter, 0, 0),
            spec("c4", Role::Counter, 0, 0),
        ],
        n_ids: 1_000_000_000,
        collision_tau: 0.01,
    };
    let err = plan_layout("too_big", &workload).unwrap_err();
    assert!(err.contains("collision budget"), "{err}");
}

#[test]
fn trace_aggregates_weights_and_roles() {
    let fields = vec![
        spec("timestamp", Role::Timestamp, 0, 0),
        spec("tenant", Role::Lookup, 8, 0),
        spec("region", Role::Lookup, 4, 0),
        spec("counter", Role::Counter, 0, 0),
    ];
    let queries = vec![
        Query {
            field: "tenant".into(),
            count: 10,
            kind: QueryKind::Range,
        },
        Query {
            field: "tenant".into(),
            count: 5,
            kind: QueryKind::Point,
        },
        Query {
            field: "region".into(),
            count: 2,
            kind: QueryKind::Point,
        },
    ];
    let planned = plan_from_trace("traced", fields, &queries, 200_000, 0.01).unwrap();
    assert_eq!(
        planned.report.order,
        vec!["timestamp", "tenant", "region", "counter"]
    );
    assert!(planned
        .report
        .widths
        .iter()
        .any(|(n, w)| n == "tenant" && *w == 3));
}

#[test]
fn unknown_query_field_is_rejected() {
    let fields = vec![spec("tenant", Role::Lookup, 8, 0)];
    let queries = vec![Query {
        field: "missing".into(),
        count: 1,
        kind: QueryKind::Point,
    }];
    let err = plan_from_trace("bad", fields, &queries, 1_000, 0.01).unwrap_err();
    assert!(err.contains("unknown field"), "{err}");
}

#[test]
fn fill_plan_is_canonical_and_stable() {
    let a = FillPlan::compile(&dbkey_layout()).unwrap();
    let b = FillPlan::compile(&dbkey_layout()).unwrap();
    assert_eq!(a.canonical(), b.canonical());
    assert_eq!(a.fingerprint(), b.fingerprint());

    let mut renamed = dbkey_layout();
    renamed.name = "dbkey_renamed".into();
    let c = FillPlan::compile(&renamed).unwrap();
    assert_ne!(a.fingerprint(), c.fingerprint());
}

#[test]
fn interpreter_is_deterministic() {
    let plan = FillPlan::compile(&dbkey_layout()).unwrap();
    let mut a = Interpreter::new(plan.clone(), SeededRng::new(31, 32));
    let mut b = Interpreter::new(plan, SeededRng::new(31, 32));
    for _ in 0..1_000 {
        assert_eq!(
            a.next_id_at(1_700_000_000_000),
            b.next_id_at(1_700_000_000_000)
        );
    }
}

#[test]
fn interpreter_generates_valid_monotonic_ids() {
    let planned = plan_layout("tenant_heavy", &tenant_workload()).unwrap();
    let plan = FillPlan::compile(&planned.layout).unwrap();
    let mut interp = Interpreter::new(plan, SeededRng::new(33, 34));
    let mut seen = HashSet::with_capacity(20_000);
    let mut prev: Option<(u64, u64)> = None;
    for _ in 0..20_000 {
        let id = interp.next_id_at(1_700_000_000_000);
        assert!(validate_id(&id, &planned.layout), "{id}");
        assert!(seen.insert(id.clone()));
        let b = uuid_to_bytes(&id).unwrap();
        let ts = read_field_u64(
            &b,
            planned
                .layout
                .fields
                .iter()
                .find(|f| f.name == "timestamp")
                .unwrap(),
        );
        let c = read_field_u64(
            &b,
            planned
                .layout
                .fields
                .iter()
                .find(|f| f.name == "counter")
                .unwrap(),
        );
        if let Some((pts, pc)) = prev {
            assert!(
                ts > pts || (ts == pts && c > pc),
                "order {pts}/{pc} -> {ts}/{c}"
            );
        }
        prev = Some((ts, c));
    }
}

#[test]
fn cost_model_matches_measured_position_points() {
    let m = CostModel::default();
    assert!((m.point_us(52) - 11.71).abs() < 0.01);
    assert!((m.point_us(56) - 14.19).abs() < 0.05);
    assert!((m.range_base_ms(52) - 22.72).abs() < 0.01);
    assert!((m.range_base_ms(56) - 29.95).abs() < 0.01);
    assert!((m.range_base_ms(0) - 7.38).abs() < 0.01);
    assert!((m.range_base_ms(2) - 22.72).abs() < 0.01);
    assert!(m.range_ms(0, 0.01) < m.range_ms(0, 0.5));
}

#[test]
fn calibrated_trace_uses_query_kind_not_just_weight() {
    let workload = Workload {
        fields: vec![
            spec("timestamp", Role::Timestamp, 0, 0),
            spec("point", Role::Lookup, 4, 1000),
            spec("range", Role::Lookup, 256, 200),
        ],
        n_ids: 1_000,
        collision_tau: 0.01,
    };
    let trace = Trace {
        queries: vec![
            TraceQuery {
                field: "point".into(),
                kind: QueryKind::Point,
                count: 1000,
                selectivity: 0.001,
            },
            TraceQuery {
                field: "range".into(),
                kind: QueryKind::Range,
                count: 200,
                selectivity: 0.2,
            },
        ],
    };
    let model = CostModel::default();
    let smith = plan_layout("mixed", &workload).unwrap();
    assert_eq!(smith.report.order, vec!["timestamp", "point", "range"]);
    let calibrated = plan_layout_with_cost("mixed", &workload, &trace, &model).unwrap();
    assert_eq!(calibrated.report.order, vec!["timestamp", "range", "point"]);
    let smith_cost = genoid::expected_cost(&smith.layout, &trace, &model);
    let calibrated_cost = calibrated.report.expected_cost_ms.unwrap();
    assert!(
        calibrated_cost < smith_cost,
        "calibrated {calibrated_cost} vs smith {smith_cost}"
    );
}

#[test]
fn calibrated_time_trace_keeps_timestamp_first() {
    let workload = Workload {
        fields: vec![
            spec("timestamp", Role::Timestamp, 0, 1000),
            spec("tenant", Role::Lookup, 8, 1),
            spec("counter", Role::Counter, 0, 0),
        ],
        n_ids: 200_000,
        collision_tau: 0.01,
    };
    let trace = Trace {
        queries: vec![
            TraceQuery {
                field: "timestamp".into(),
                kind: QueryKind::Range,
                count: 1000,
                selectivity: 0.2,
            },
            TraceQuery {
                field: "tenant".into(),
                kind: QueryKind::Range,
                count: 1,
                selectivity: 0.2,
            },
        ],
    };
    let planned = plan_layout_with_cost("time", &workload, &trace, &CostModel::default()).unwrap();
    assert_eq!(planned.report.order.first().unwrap(), "timestamp");
    assert!(planned.report.expected_cost_ms.unwrap().is_finite());
}

#[test]
fn calibrated_trace_rejects_unknown_field() {
    let workload = Workload {
        fields: vec![spec("tenant", Role::Lookup, 8, 0)],
        n_ids: 1_000,
        collision_tau: 0.01,
    };
    let trace = Trace {
        queries: vec![TraceQuery {
            field: "missing".into(),
            kind: QueryKind::Point,
            count: 1,
            selectivity: 0.001,
        }],
    };
    let err = plan_layout_with_cost("bad", &workload, &trace, &CostModel::default()).unwrap_err();
    assert!(err.contains("unknown field"), "{err}");
}

#[test]
fn trace_cost_sets_roles_and_weights() {
    let fields = vec![
        spec("timestamp", Role::Timestamp, 0, 0),
        spec("tenant", Role::Lookup, 8, 0),
        spec("counter", Role::Counter, 0, 0),
    ];
    let trace = Trace {
        queries: vec![TraceQuery {
            field: "tenant".into(),
            kind: QueryKind::Range,
            count: 42,
            selectivity: 0.3,
        }],
    };
    let planned = plan_from_trace_cost(
        "traced",
        fields,
        &trace,
        200_000,
        0.01,
        &CostModel::default(),
    )
    .unwrap();
    assert!(planned.report.order.contains(&"tenant".to_string()));
    assert_eq!(
        planned.report.expected_cost_ms.unwrap(),
        42.0 * CostModel::default().range_ms(52, 0.3)
    );
}

fn packed_layout() -> genoid::V8Layout {
    complete_layout(
        "packed",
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
                name: "a".into(),
                start: 52,
                length: 8,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![1, 2, 3, 4, 5]),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "b".into(),
                start: 66,
                length: 8,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    min: Some(10),
                    max: Some(245),
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "c".into(),
                start: 74,
                length: 4,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![7, 9]),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

#[test]
fn interpreter_ids_are_valid_for_every_layout() {
    let planned = plan_layout("tenant_heavy", &tenant_workload()).unwrap();
    let layouts = vec![
        dbkey_layout(),
        multitenant_layout(),
        conformance_layout(),
        packed_layout(),
        planned.layout,
    ];
    for layout in &layouts {
        let plan = FillPlan::compile(layout).unwrap();
        let mut interp = Interpreter::new(plan, SeededRng::new(42, 0x9E37));
        for tick in [1000u64, 1000, 999, 1001, 1001, 2000, 2000] {
            let id = interp.next_id_at(tick);
            assert!(
                validate_id(&id, layout),
                "layout {} tick {tick}: {id}",
                layout.name
            );
        }
    }
}

#[test]
fn packed_groups_form_one_joint_draw() {
    let plan = FillPlan::compile(&packed_layout()).unwrap();
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].len(), 3);
    let source = generate_rust(&plan);
    assert!(source.contains("bounded_u128(entropy, 2360)"), "{source}");
    assert!(source.contains("allowed_"), "{source}");
    assert!(source.contains("Generated from fill plan"), "{source}");
    assert_eq!(source, generate_rust(&plan), "codegen is deterministic");
}

#[test]
fn oversized_domain_stays_a_singleton_group() {
    let layout = complete_layout(
        "huge-range",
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
                name: "wide".into(),
                start: 66,
                length: 40,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    min: Some(0),
                    max: Some((1u64 << 40) - 1),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    );
    let plan = FillPlan::compile(&layout).unwrap();
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].len(), 1);
    let mut interp = Interpreter::new(plan, SeededRng::new(3, 4));
    assert!(validate_id(&interp.next_id_at(1000), &layout));
}
