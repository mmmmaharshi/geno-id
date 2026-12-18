//! Keyed integrity and field-encryption tests.
#![allow(deprecated)]

use genoid::{
    gen_structured_many_seeded_at, hmac_sha256, layout_id, mask, mask_authenticated, mask_fresh,
    mask_with_nonce, seal, seal_tag, unmask, unmask_authenticated, unmask_with_nonce, validate_id,
    validate_layout, verify, verify_legacy, verify_tag, verify_tag_legacy, FieldType, SeededRng,
    V8Field, V8Layout,
};

fn f(name: &str, start: usize, length: usize, ftype: FieldType) -> V8Field {
    V8Field {
        name: name.into(),
        start,
        length,
        ftype,
        constraint: None,
        value: None,
    }
}

fn secure_layout() -> V8Layout {
    V8Layout {
        name: "secure".into(),
        fields: vec![
            f("tenant", 52, 12, FieldType::Encrypted),
            f("mac", 66, 32, FieldType::Mac),
        ],
    }
}

fn sample() -> String {
    let layout = secure_layout();
    let mut rng = SeededRng::new(41, 42);
    gen_structured_many_seeded_at(&layout, 1, 1_700_000_000_000, &mut rng)
        .pop()
        .unwrap()
}

#[test]
fn hmac_matches_rfc4231_case_2() {
    let tag = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
    let expected: [u8; 32] = [
        0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e, 0x6a, 0x04, 0x24, 0x26, 0x08, 0x95, 0x75,
        0xc7, 0x5a, 0x00, 0x3f, 0x08, 0x9d, 0x27, 0x39, 0x83, 0x9d, 0xec, 0x58, 0xb9, 0x64, 0xec,
        0x38, 0x43,
    ];
    assert_eq!(tag, expected);
}

#[test]
fn seal_then_verify_roundtrip_and_tamper() {
    let layout = secure_layout();
    let key = [7u8; 32];
    let masked = mask(&sample(), &layout, &key).unwrap();
    let sealed = seal(&masked, &layout, &key).unwrap();
    assert!(verify(&sealed, &layout, &key).unwrap());
    assert_eq!(sealed.len(), 36);

    let mut b = genoid::uuid_to_bytes(&sealed).unwrap();
    b[7] ^= 1;
    let tampered = genoid::to_uuid_string(&b);
    assert!(!verify(&tampered, &layout, &key).unwrap());

    let wrong = [8u8; 32];
    assert!(!verify(&sealed, &layout, &wrong).unwrap());
}

#[test]
fn seal_covers_every_identifier_bit() {
    let layout = secure_layout();
    let key = [13u8; 32];
    let sealed = seal(&mask(&sample(), &layout, &key).unwrap(), &layout, &key).unwrap();
    let original = genoid::uuid_to_bytes(&sealed).unwrap();
    for bit in 0..128usize {
        let mut b = original;
        b[bit / 8] ^= 1 << (7 - (bit % 8));
        let tampered = genoid::to_uuid_string(&b);
        assert!(
            !verify(&tampered, &layout, &key).unwrap(),
            "tamper at bit {bit} was accepted"
        );
    }
}

#[test]
fn mask_and_unmask_are_involutive() {
    let layout = secure_layout();
    let key = [9u8; 32];
    let id = sample();
    let masked = mask(&id, &layout, &key).unwrap();
    assert_ne!(masked, id);
    assert_eq!(unmask(&masked, &layout, &key).unwrap(), id);
    assert_eq!(mask(&masked, &layout, &key).unwrap(), id);
}

#[test]
fn mask_with_nonce_roundtrip_and_uniqueness() {
    let layout = secure_layout();
    let key = [5u8; 32];
    let id = sample();
    let n1 = [1u8; 16];
    let n2 = [2u8; 16];
    let m1 = mask_with_nonce(&id, &layout, &key, &n1).unwrap();
    let m2 = mask_with_nonce(&id, &layout, &key, &n2).unwrap();
    assert_ne!(m1, m2, "different nonces must give different ciphertexts");
    assert_eq!(unmask_with_nonce(&m1, &layout, &key, &n1).unwrap(), id);
    assert_eq!(mask_with_nonce(&m1, &layout, &key, &n1).unwrap(), id);
}

#[test]
fn full_tag_roundtrip_and_tamper() {
    let layout = secure_layout();
    let key = [3u8; 32];
    let id = sample();
    let tag = seal_tag(&id, &layout, &key).unwrap();
    assert!(verify_tag(&id, &layout, &key, &tag).unwrap());
    let mut bad = tag;
    bad[31] ^= 1;
    assert!(!verify_tag(&id, &layout, &key, &bad).unwrap());
    assert!(!verify_tag(&id, &layout, &[4u8; 32], &tag).unwrap());
}

#[test]
fn mask_fresh_returns_a_working_nonce() {
    let layout = secure_layout();
    let key = [6u8; 32];
    let id = sample();
    let (m1, n1) = mask_fresh(&id, &layout, &key).unwrap();
    let (m2, n2) = mask_fresh(&id, &layout, &key).unwrap();
    assert_ne!(n1, n2);
    assert_ne!(m1, m2);
    assert_eq!(unmask_with_nonce(&m1, &layout, &key, &n1).unwrap(), id);
    assert_eq!(unmask_with_nonce(&m2, &layout, &key, &n2).unwrap(), id);
}

#[test]
fn legacy_tag_is_only_accepted_by_the_legacy_api() {
    let layout = secure_layout();
    let key = [8u8; 32];
    let mac = layout
        .fields
        .iter()
        .find(|f| f.ftype == FieldType::Mac)
        .unwrap();
    let mut b = genoid::uuid_to_bytes(&sample()).unwrap();
    for i in 0..mac.length {
        let pos = mac.start + i;
        b[pos / 8] &= !(1 << (7 - pos % 8));
    }
    let mut msg = Vec::new();
    msg.extend_from_slice(&layout_id(&layout));
    msg.extend_from_slice(&b);
    let tag = hmac_sha256(&key, &msg);
    let v = u64::from_be_bytes(tag[..8].try_into().unwrap()) >> (64 - mac.length);
    for i in 0..mac.length {
        let pos = mac.start + i;
        if (v >> (mac.length - 1 - i)) & 1 == 1 {
            b[pos / 8] |= 1 << (7 - pos % 8);
        }
    }
    let id = genoid::to_uuid_string(&b);
    assert!(
        !verify(&id, &layout, &key).unwrap(),
        "strict verify must reject legacy"
    );
    assert!(verify_legacy(&id, &layout, &key).unwrap());
    assert!(!verify_tag(&id, &layout, &key, &tag).unwrap());
    assert!(verify_tag_legacy(&id, &layout, &key, &tag).unwrap());
}

#[test]
fn authenticated_mask_roundtrip_and_tamper() {
    let layout = secure_layout();
    let key = [2u8; 32];
    let id = sample();
    let m = mask_authenticated(&id, &layout, &key).unwrap();
    assert_eq!(unmask_authenticated(&m, &layout, &key).unwrap(), id);

    let mut bad = m.clone();
    let mut b = genoid::uuid_to_bytes(&bad.id).unwrap();
    b[0] ^= 1;
    bad.id = genoid::to_uuid_string(&b);
    assert!(unmask_authenticated(&bad, &layout, &key).is_err());

    let mut bad = m.clone();
    bad.nonce[0] ^= 1;
    assert!(unmask_authenticated(&bad, &layout, &key).is_err());

    let mut bad = m.clone();
    bad.tag[0] ^= 1;
    assert!(unmask_authenticated(&bad, &layout, &key).is_err());

    assert!(unmask_authenticated(&m, &layout, &[3u8; 32]).is_err());
}

#[test]
fn sealed_id_is_still_a_valid_v8() {
    let layout = secure_layout();
    let key = [11u8; 32];
    let sealed = seal(&mask(&sample(), &layout, &key).unwrap(), &layout, &key).unwrap();
    let b = genoid::uuid_to_bytes(&sealed).unwrap();
    assert_eq!(b[6] >> 4, 0x8);
    assert_eq!(b[8] >> 6, 0b10);
    assert!(validate_id(&sealed, &layout));
}

#[test]
fn missing_or_duplicate_mac_is_an_error() {
    let key = [1u8; 32];
    let id = sample();
    let no_mac = V8Layout {
        name: "no_mac".into(),
        fields: vec![f("tenant", 52, 12, FieldType::Encrypted)],
    };
    assert!(seal(&id, &no_mac, &key).is_err());

    let two = V8Layout {
        name: "two_mac".into(),
        fields: vec![
            f("mac1", 0, 32, FieldType::Mac),
            f("mac2", 32, 32, FieldType::Mac),
        ],
    };
    assert!(seal(&id, &two, &key).is_err());
}

#[test]
fn invalid_secure_fields_are_rejected() {
    let bad_mac = V8Layout {
        name: "bad".into(),
        fields: vec![f("mac", 0, 16, FieldType::Mac)],
    };
    assert!(validate_layout(&bad_mac).is_err());

    let wide = V8Layout {
        name: "wide".into(),
        fields: vec![f("tenant", 0, 65, FieldType::Encrypted)],
    };
    assert!(validate_layout(&wide).is_err());
}

#[test]
fn hmac_matches_rfc4231_case_1() {
    let tag = hmac_sha256(&[0x0bu8; 20], b"Hi There");
    let expected: [u8; 32] = [
        0xb0, 0x34, 0x4c, 0x61, 0xd8, 0xdb, 0x38, 0x53, 0x5c, 0xa8, 0xaf, 0xce, 0xaf, 0x0b, 0xf1,
        0x2b, 0x88, 0x1d, 0xc2, 0x00, 0xc9, 0x83, 0x3d, 0xa7, 0x26, 0xe9, 0x37, 0x6c, 0x2e, 0x32,
        0xcf, 0xf7,
    ];
    assert_eq!(tag, expected);
}

#[test]
fn hmac_matches_rfc4231_case_6_long_key() {
    let tag = hmac_sha256(
        &[0xaau8; 131],
        b"Test Using Larger Than Block-Size Key - Hash Key First",
    );
    let expected: [u8; 32] = [
        0x60, 0xe4, 0x31, 0x59, 0x1e, 0xe0, 0xb6, 0x7f, 0x0d, 0x8a, 0x26, 0xaa, 0xcb, 0xf5, 0xb7,
        0x7f, 0x8e, 0x0b, 0xc6, 0x21, 0x37, 0x28, 0xc5, 0x14, 0x05, 0x46, 0x04, 0x0f, 0x0e, 0xe3,
        0x7f, 0x54,
    ];
    assert_eq!(tag, expected);
}
