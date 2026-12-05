//! Compiler IR, interpreter, and workload-allocation tests.

use std::collections::HashSet;

use genoid::{
    dbkey_layout, plan_from_trace, plan_layout, read_field_u64, required_residual, uuid_to_bytes,
    validate_id, FieldSpec, FillPlan, Interpreter, Query, QueryKind, Role, SeededRng, Workload,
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
fn required_residual_is_the_birthday_bound() {
    assert_eq!(required_residual(1, 0.01), 0);
    assert_eq!(required_residual(0, 0.01), 0);
    assert_eq!(required_residual(2_000_000, 0.0), 0);
    assert_eq!(required_residual(2_000_000, 0.01), 48);
    assert!(required_residual(1_000_000_000, 0.01) > required_residual(2_000_000, 0.01));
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
    // a: 12/4 = 3, b: 10/2 = 5, so b first.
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
