use crate::structured::{
    copy_field, force_version_variant, get_field_value, read_field_u64, repair_constraints,
    validate_layout, write_field_value, CompiledLayout, Constraint, FieldType, V8Field, V8Layout,
};
use crate::uuid::{parse_hyphenated, write_hyphenated};
use crate::{mutate_child, scramble_byte, SeededRng};

fn test_field(start: usize, length: usize) -> V8Field {
    V8Field {
        name: "f".into(),
        start,
        length,
        ftype: FieldType::Random,
        constraint: None,
        value: None,
    }
}

fn any_field_bounds(max_len: usize) -> (usize, usize) {
    let start: usize = kani::any();
    let length: usize = kani::any();
    kani::assume(start + length <= 128);
    kani::assume(length >= 1 && length <= max_len);
    (start, length)
}

#[kani::proof]
#[kani::unwind(49)]
fn field_write_read_roundtrip() {
    let bytes: [u8; 16] = kani::any();
    let (start, length) = any_field_bounds(48);
    let value: u64 = kani::any();
    let f = test_field(start, length);
    let mut buf = bytes;
    write_field_value(&mut buf, &f, value);
    let mask = if length >= 64 {
        u64::MAX
    } else {
        (1u64 << length) - 1
    };
    kani::assert(
        get_field_value(&buf, &f) == (value & mask) as u128,
        "write then read returns written bits",
    );
}

#[kani::proof]
fn force_version_variant_nibbles() {
    let mut bytes: [u8; 16] = kani::any();
    force_version_variant(&mut bytes);
    kani::assert(bytes[6] >> 4 == 0x8, "version nibble forced to 8");
    kani::assert(bytes[8] >> 6 == 0b10, "variant forced to 10xx");
}

#[kani::proof]
#[kani::unwind(49)]
fn copy_field_preserves() {
    let src: [u8; 16] = kani::any();
    let mut dst: [u8; 16] = kani::any();
    let (start, length) = any_field_bounds(48);
    let f = test_field(start, length);
    copy_field(&mut dst, &src, &f);
    kani::assert(
        get_field_value(&dst, &f) == get_field_value(&src, &f),
        "copied field reads back source value",
    );
}

#[kani::proof]
#[kani::unwind(65)]
fn read_u64_matches_u128() {
    let bytes: [u8; 16] = kani::any();
    let (start, length) = any_field_bounds(64);
    let f = test_field(start, length);
    kani::assert(
        read_field_u64(&bytes, &f) as u128 == get_field_value(&bytes, &f),
        "u64 read agrees with u128 oracle for width <= 64",
    );
}

fn three_field_layout() -> V8Layout {
    V8Layout {
        name: "kani3".into(),
        fields: vec![
            V8Field {
                name: "a".into(),
                start: 0,
                length: 16,
                ftype: FieldType::Random,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "b".into(),
                start: 16,
                length: 16,
                ftype: FieldType::Random,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "c".into(),
                start: 66,
                length: 16,
                ftype: FieldType::Random,
                constraint: None,
                value: None,
            },
        ],
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn compose_select_picks_parent_bits() {
    let layout = three_field_layout();
    let compiled = CompiledLayout::new(&layout).expect("kani layout valid");
    let a: [u8; 16] = kani::any();
    let b: [u8; 16] = kani::any();
    let select: u64 = kani::any();
    let child = crate::structured::compose_structured_compiled(&compiled, &a, &b, select);
    for (fi, f) in layout.fields.iter().enumerate() {
        let want = if ((select >> fi) & 1) == 1 {
            get_field_value(&a, f)
        } else {
            get_field_value(&b, f)
        };
        kani::assert(
            get_field_value(&child, f) == want,
            "each composed field equals the selected parent field",
        );
    }
    kani::assert(child[6] >> 4 == 0x8, "composed version nibble is 8");
    kani::assert(child[8] >> 6 == 0b10, "composed variant is 10xx");
}

#[kani::proof]
#[kani::unwind(17)]
fn validate_layout_accepts_and_rejects() {
    let good = three_field_layout();
    kani::assert(
        validate_layout(&good).is_ok(),
        "disjoint in-range layout validates",
    );
    let mut overlap = three_field_layout();
    overlap.fields[1].start = 8;
    kani::assert(
        validate_layout(&overlap).is_err(),
        "overlapping fields rejected",
    );
    let mut oor = three_field_layout();
    oor.fields[2].start = 120;
    oor.fields[2].length = 16;
    kani::assert(
        validate_layout(&oor).is_err(),
        "out-of-range field rejected",
    );
    let mut forced = three_field_layout();
    forced.fields[0].start = 48;
    forced.fields[0].length = 8;
    kani::assert(
        validate_layout(&forced).is_err(),
        "field covering forced bits rejected",
    );
}

#[kani::proof]
#[kani::unwind(17)]
fn seeded_rng_deterministic() {
    let s0: u32 = kani::any();
    let s1: u32 = kani::any();
    let mut r1 = SeededRng::new(s0, s1);
    let mut r2 = SeededRng::new(s0, s1);
    let mut a = [0u8; 64];
    let mut b = [0u8; 64];
    r1.fill(&mut a);
    r2.fill(&mut b);
    kani::assert(a == b, "same seeds give byte-identical output");
}

#[kani::proof]
fn scramble_byte_spec() {
    let b: u8 = kani::any();
    let rot = (b << 3) | (b >> 5);
    kani::assert(scramble_byte(b) == b ^ rot, "scramble is byte XOR rotl3");
}

#[kani::proof]
#[kani::unwind(17)]
fn mutate_child_single_byte() {
    let old: [u8; 16] = kani::any();
    let mut child = old;
    let pos: usize = kani::any();
    let mix: u8 = kani::any();
    let use_scramble: bool = kani::any();
    mutate_child(&mut child, pos, mix, use_scramble);
    let expect = if use_scramble {
        scramble_byte(mix)
    } else {
        mix
    };
    for i in 0..16 {
        if i == pos % 16 {
            kani::assert(child[i] == old[i] ^ expect, "target byte mixed");
        } else {
            kani::assert(child[i] == old[i], "other bytes untouched");
        }
    }
}

#[kani::proof]
#[kani::unwind(37)]
fn uuid_hyphenated_roundtrip() {
    let bytes: [u8; 16] = kani::any();
    let mut out = [0u8; 36];
    let s = write_hyphenated(&bytes, &mut out);
    kani::assert(
        s.as_bytes()[8] == b'-'
            && s.as_bytes()[13] == b'-'
            && s.as_bytes()[18] == b'-'
            && s.as_bytes()[23] == b'-',
        "hyphens at 8/13/18/23",
    );
    let back = parse_hyphenated(s).expect("written UUID parses");
    kani::assert(back == bytes, "parse inverts format");
}

#[kani::proof]
#[kani::unwind(17)]
fn repair_keeps_admissible() {
    let layout = V8Layout {
        name: "kanirep".into(),
        fields: vec![
            V8Field {
                name: "shard".into(),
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
                name: "window".into(),
                start: 0,
                length: 12,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    min: Some(100),
                    max: Some(4999),
                    ..Default::default()
                }),
                value: None,
            },
        ],
    };
    let mut bytes: [u8; 16] = kani::any();
    let seed: u32 = kani::any();
    let mut state = seed;
    let repairs = repair_constraints(&layout, &mut bytes, |bound: u32| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state % bound.max(1)
    });
    kani::assert(repairs <= 2, "repairs bounded by constrained field count");
    for f in &layout.fields {
        let c = f.constraint.as_ref().expect("kani layout constrained");
        kani::assert(
            crate::structured::allowed_ok(c, read_field_u64(&bytes, f)),
            "repaired value admissible",
        );
    }
}
