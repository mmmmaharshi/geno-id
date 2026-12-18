//! Public-surface robustness: no API may abort on data it accepts.
//!
//! The corpus is deterministic, so a failure reproduces exactly.

use genoid::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn panics(name: &str, f: impl FnOnce()) -> bool {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let out = catch_unwind(AssertUnwindSafe(f));
    std::panic::set_hook(prev);
    if out.is_err() {
        eprintln!("panicked: {name}");
        true
    } else {
        false
    }
}

fn alphabet() -> Vec<String> {
    let mut v = vec![
        String::new(),
        "-".into(),
        "--".into(),
        "------------------------------------".into(),
        "123e4567-e89b-12d3-a456-426614174000".into(),
        "123E4567-E89B-12D3-A456-426614174000".into(),
        "123e4567e89b12d3a456426614174000".into(),
        "123e4567-e89b-12d3-a456".into(),
        "123e4567-e89b-12d3-a456-42661417400g".into(),
        "é23e4567-e89b-12d3-a456-426614174000".into(),
        "123e4567-e89b-12d3-a456-4266141740000".into(),
        "\u{0}".repeat(36),
        "a".repeat(10_000),
    ];
    let mut rng = SeededRng::new(7, 11);
    let chars: Vec<char> = "0123456789abcdefABCDEF-gz é".chars().collect();
    for _ in 0..500 {
        let mut s = String::new();
        let len = (rng.next_u32() % 40) as usize;
        for _ in 0..len {
            s.push(chars[(rng.next_u32() as usize) % chars.len()]);
        }
        v.push(s);
    }
    v
}

#[test]
fn parsers_never_panic() {
    let mut bad = 0;
    for s in alphabet() {
        bad += panics(&format!("uuid_to_bytes({s:?})"), || {
            let _ = uuid_to_bytes(&s);
        }) as usize;
        bad += panics(&format!("try_to_uuid_string({s:?})"), || {
            let _ = try_to_uuid_string(s.as_bytes());
        }) as usize;
    }
    assert_eq!(bad, 0, "parsers must return Err instead of aborting");
}

#[test]
fn field_accessors_survive_random_geometry() {
    let mut rng = SeededRng::new(3, 5);
    let mut bad = 0;
    for _ in 0..20_000 {
        let f = V8Field {
            name: "f".into(),
            start: (rng.next_u32() as usize) % 200,
            length: (rng.next_u32() as usize) % 200,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        };
        let short = vec![0u8; (rng.next_u32() % 17) as usize];
        let mut dst = vec![0u8; 16];
        bad += panics("get_field_value", || {
            let _ = get_field_value(&short, &f);
        }) as usize;
        bad += panics("read_field_u64", || {
            let _ = read_field_u64(&short, &f);
        }) as usize;
        bad += panics("write_field_value", || {
            let mut b = short.clone();
            write_field_value(&mut b, &f, 7);
        }) as usize;
        bad += panics("copy_field", || {
            copy_field(&mut dst, &short, &f);
        }) as usize;
        bad += panics("stamp_version_variant", || {
            let mut b = short.clone();
            stamp_version_variant(&mut b, 8);
        }) as usize;
    }
    assert_eq!(bad, 0, "field helpers must not abort on invalid geometry");
}

#[test]
fn repair_survives_short_buffers() {
    let layout = dbkey_layout();
    let mut bad = 0;
    for len in 0..17usize {
        let mut buf = vec![0u8; len];
        bad += panics("repair_constraints_entropy", || {
            let mut e = OsRng;
            let _ = repair_constraints_entropy(&layout, &mut buf, &mut e);
        }) as usize;
    }
    assert_eq!(bad, 0);
}

#[test]
fn generators_reject_invalid_layouts_instead_of_aborting() {
    let mut bad = 0;
    for field in [
        V8Field {
            name: "t".into(),
            start: 120,
            length: 20,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        },
        V8Field {
            name: "dup".into(),
            start: 0,
            length: 8,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        },
    ] {
        let layout = V8Layout {
            name: "bad".into(),
            fields: vec![field, field_dup()],
        };
        assert!(validate_layout(&layout).is_err() || layout.fields.len() == 1);
        bad += panics("StructuredGenerator::new", || {
            let _ = StructuredGenerator::new(layout.clone(), OsRng);
        }) as usize;
    }
    assert_eq!(bad, 0);
}

fn field_dup() -> V8Field {
    V8Field {
        name: "dup".into(),
        start: 0,
        length: 8,
        ftype: FieldType::Random,
        constraint: None,
        value: None,
    }
}

#[test]
fn invalid_layout_has_a_fallible_path() {
    let layout = V8Layout {
        name: "bad".into(),
        fields: vec![V8Field {
            name: "wide".into(),
            start: 120,
            length: 20,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        }],
    };
    assert!(validate_layout(&layout).is_err());
    let mut bad = 0;
    bad += panics("try_gen_structured_single_at", || {
        let r = try_gen_structured_single_at(&layout, 1_700_000_000_000);
        assert!(r.is_err(), "invalid layout must be an error");
    }) as usize;
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = catch_unwind(AssertUnwindSafe(|| gen_structured_single(&layout)));
    std::panic::set_hook(prev);
    assert!(
        r.is_err(),
        "the infallible form keeps its documented contract"
    );
    assert_eq!(bad, 0);
}

#[test]
fn documented_panics_are_the_only_ones() {
    let short = [0u8; 15];
    assert!(try_to_uuid_string(&short).is_err());
    assert_eq!(try_to_uuid_string(&[0u8; 16]).unwrap().len(), 36);
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = catch_unwind(AssertUnwindSafe(|| to_uuid_string(&short)));
    std::panic::set_hook(prev);
    assert!(r.is_err(), "to_uuid_string keeps its documented contract");
}

#[test]
fn fixed_and_counter_reject_ignored_constraints() {
    let fixed = V8Field {
        name: "f".into(),
        start: 0,
        length: 8,
        ftype: FieldType::Fixed,
        constraint: Some(Constraint {
            allowed: Some(vec![1, 2]),
            ..Default::default()
        }),
        value: Some(1),
    };
    assert!(validate_layout(&V8Layout {
        name: "fixed-constraint".into(),
        fields: vec![fixed],
    })
    .is_err());

    let counter = V8Field {
        name: "c".into(),
        start: 0,
        length: 16,
        ftype: FieldType::Counter,
        constraint: Some(Constraint {
            monotonic: true,
            allowed: Some(vec![1, 2]),
            ..Default::default()
        }),
        value: None,
    };
    assert!(validate_layout(&V8Layout {
        name: "counter-constraint".into(),
        fields: vec![counter],
    })
    .is_err());
}

#[test]
fn oversized_start_is_rejected_without_wrapping() {
    let layout = V8Layout {
        name: "huge".into(),
        fields: vec![V8Field {
            name: "f".into(),
            start: usize::MAX,
            length: 1,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        }],
    };
    assert!(validate_layout(&layout).is_err());
    let out = complete_layout("huge", layout.fields.clone());
    assert_eq!(out.name, "huge");
}

#[test]
fn duplicate_allowed_values_are_rejected() {
    let layout = V8Layout {
        name: "dup".into(),
        fields: vec![V8Field {
            name: "s".into(),
            start: 0,
            length: 4,
            ftype: FieldType::Shard,
            constraint: Some(Constraint {
                allowed: Some(vec![1, 1, 2]),
                ..Default::default()
            }),
            value: None,
        }],
    };
    assert!(validate_layout(&layout).is_err());
}
