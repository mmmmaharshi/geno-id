//! Fixtures shared by the integration tests.

use genoid::{complete_layout, Constraint, FieldType, V8Field, V8Layout};

#[allow(dead_code)]
pub fn multi_layout() -> V8Layout {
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
