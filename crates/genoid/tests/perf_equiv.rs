//! Cross-path equivalence: composed bytes, generator streams, and sealing.
#![allow(deprecated)]

use genoid::*;

#[test]
fn compose_structured_matches_compiled_path() {
    let layouts = [
        dbkey_layout(),
        multitenant_layout(),
        eventsourcing_layout(),
        conformance_layout(),
    ];
    for layout in &layouts {
        let compiled = CompiledLayout::new(layout).unwrap();
        let mut rng = SeededRng::new(11, 13);
        for _ in 0..200 {
            let mut a = [0u8; 16];
            let mut b = [0u8; 16];
            rng.fill(&mut a);
            rng.fill(&mut b);
            let sel = rng.next_u64();
            let via_layout = compose_structured(layout, &a, &b, sel);
            let via_compiled = compose_structured_compiled(&compiled, &a, &b, sel);
            assert_eq!(via_layout, via_compiled, "layout {}", layout.name);
        }
    }
}

#[test]
fn generator_stream_matches_batch_api() {
    let layout = dbkey_layout();
    let mut stream = StructuredGenerator::new(layout.clone(), SeededRng::new(5, 7)).unwrap();
    let streamed: Vec<String> = (0..200)
        .map(|_| stream.next_at(1_700_000_000_000))
        .collect();

    let mut rng = SeededRng::new(5, 7);
    let batched = gen_structured_many_seeded_at(&layout, 200, 1_700_000_000_000, &mut rng);
    assert_eq!(streamed.len(), batched.len());
    for (i, (a, b)) in streamed.iter().zip(batched.iter()).enumerate() {
        assert_eq!(a, b, "id {i} differs between stream and batch");
    }
}

#[test]
fn seal_and_verify_roundtrip_with_two_encrypted_fields() {
    let layout = complete_layout(
        "seal2",
        vec![
            V8Field {
                name: "ts".into(),
                start: 0,
                length: 48,
                ftype: FieldType::TimestampMs,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "e1".into(),
                start: 52,
                length: 12,
                ftype: FieldType::Encrypted,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "e2".into(),
                start: 66,
                length: 20,
                ftype: FieldType::Encrypted,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "mac".into(),
                start: 86,
                length: 32,
                ftype: FieldType::Mac,
                constraint: None,
                value: None,
            },
        ],
    );
    validate_layout(&layout).unwrap();
    let key = [9u8; 32];
    let id = gen_structured_single(&layout);
    let sealed = seal(&id, &layout, &key).unwrap();
    assert!(verify(&sealed, &layout, &key).unwrap());
    let masked = mask(&sealed, &layout, &key).unwrap();
    assert_ne!(masked, sealed);
    let unmasked = unmask(&masked, &layout, &key).unwrap();
    assert_eq!(unmasked, sealed);
    let other = [8u8; 32];
    assert!(!verify(&sealed, &layout, &other).unwrap());
}
