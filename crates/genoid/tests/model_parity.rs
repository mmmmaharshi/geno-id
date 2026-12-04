use genoid::{
    compose_structured, copy_field, force_version_variant, get_field_value, scramble_byte,
    to_uuid_string, validate_layout, write_field_value, Constraint, FieldType, SeededRng, V8Field,
    V8Layout,
};

macro_rules! emit {
    ($buf:ident, $($arg:tt)*) => {{
        use std::fmt::Write as _;
        let _ = writeln!($buf, $($arg)*);
    }};
}

fn next_s(s: u32) -> u32 {
    s.wrapping_mul(1664525).wrapping_add(1013904223)
}

fn gen_bytes(n: usize, mut s: u32) -> (Vec<u8>, u32) {
    let mut v = Vec::new();
    for _ in 0..n {
        v.push((s % 256) as u8);
        s = next_s(s);
    }
    (v, s)
}

fn field(name: &str, start: usize, length: usize) -> V8Field {
    V8Field {
        name: name.into(),
        start,
        length,
        ftype: FieldType::Random,
        constraint: None,
        value: None,
    }
}

fn show(b: &[u8]) -> String {
    b.iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn model_parity_vectors() {
    let mut out = String::new();
    let wf = field("w", 3, 20);
    let cf = field("c", 0, 8);
    let layout = V8Layout {
        name: "parity".into(),
        fields: vec![
            field("f0", 0, 8),
            field("f1", 8, 8),
            field("f2", 72, 16),
            field("f3", 88, 16),
        ],
    };
    for i in 0u32..40 {
        let seed = (i as u64 * 2654435761 + 12345) as u32;
        let (d, s1) = gen_bytes(16, seed);
        let (src, s2) = gen_bytes(16, s1);
        let mut dst = [0u8; 16];
        dst.copy_from_slice(&d);
        let mut src_b = [0u8; 16];
        src_b.copy_from_slice(&src);
        let v = (s2 % 1048576) as u64;
        let mut dst1 = dst;
        write_field_value(&mut dst1, &wf, v);
        let g = get_field_value(&dst1, &wf);
        let mut dst2 = dst1;
        copy_field(&mut dst2, &src_b, &cf);
        let mut dst3 = dst2;
        force_version_variant(&mut dst3);
        let mut comp = compose_structured(&layout, &dst, &src_b, (s2 % 16) as u64);
        force_version_variant(&mut comp);
        emit!(out, "write {} {} {}", i, show(&dst3), g);
        emit!(out, "compose {} {}", i, show(&comp));
        let text = to_uuid_string(&dst3).replace("-", "");
        emit!(out, "hex {} {}", i, text);
        emit!(out, "scramble {} {}", i, scramble_byte(dst[0]));
    }
    for len in [1usize, 2, 7, 8, 16, 20, 32, 48, 64] {
        for start in [0usize, 3, 7] {
            let mask = if len >= 64 {
                u64::MAX
            } else {
                (1u64 << len) - 1
            };
            for v in [0, 1, mask, 0xABCDE12345u64 & mask] {
                let mut b = [0u8; 16];
                let f = field("e", start, len);
                write_field_value(&mut b, &f, v);
                emit!(
                    out,
                    "edge {} {} {} {} {}",
                    len,
                    start,
                    v,
                    show(&b),
                    get_field_value(&b, &f)
                );
            }
        }
    }
    for (idx, (a, b)) in [(0u32, 0u32), (0xDEADBEEF, 0x4F15F00D)].iter().enumerate() {
        let mut r = SeededRng::new(*a, *b);
        let mut buf = [0u8; 16];
        r.fill(&mut buf);
        emit!(out, "rng {} {}", idx, show(&buf));
    }
    let layouts: Vec<Vec<V8Field>> = vec![
        vec![field("a", 0, 8), field("b", 8, 8)],
        vec![field("a", 0, 8), field("b", 4, 8)],
        vec![field("a", 120, 16)],
        vec![field("a", 48, 4)],
        vec![field("a", 0, 1)],
        vec![field("a", 64, 2)],
    ];
    for (i, fields) in layouts.into_iter().enumerate() {
        let l = V8Layout {
            name: format!("l{}", i),
            fields,
        };
        emit!(out, "layout {} {}", i, validate_layout(&l).is_ok());
    }
    let _ = Constraint::default();

    // Exhaustive force-step coverage: all 2^16 pairs of bytes 6 and 8.
    // Other bytes are filler; the self-check below verifies the step copies them.
    for b6 in 0..256u32 {
        for b8 in 0..256u32 {
            let mut a = [0u8; 16];
            let mut b = [0u8; 16];
            for i in 0..16 {
                if i != 6 && i != 8 {
                    a[i] = ((i as u32 * 37 + b6 * 3 + b8 * 5) % 256) as u8;
                    b[i] = ((i as u32 * 11 + b6 * 7 + b8 * 13 + 1) % 256) as u8;
                }
            }
            a[6] = b6 as u8;
            a[8] = b8 as u8;
            b[6] = b6 as u8;
            b[8] = b8 as u8;
            let mut ra = a;
            force_version_variant(&mut ra);
            let mut rb = b;
            force_version_variant(&mut rb);
            assert_eq!(ra[6], rb[6], "forced byte 6 depends on other bytes");
            assert_eq!(ra[8], rb[8], "forced byte 8 depends on other bytes");
            for i in 0..16 {
                if i != 6 && i != 8 {
                    assert_eq!(ra[i], a[i], "force step changed byte {}", i);
                }
            }
            emit!(out, "fvv {} {} {}", b6, b8, show(&ra));
        }
    }
    // Exhaustive scramble coverage: the whole 256-value domain.
    for x in 0..256u32 {
        emit!(out, "scr {} {}", x, scramble_byte(x as u8));
    }

    // Exhaustive field-copy coverage: for every width 1..7, every pair of parent
    // field values, and both selector bits, the child copies the chosen parent.
    for w in 1..8usize {
        let fld = field("fc", 0, w);
        let layout = V8Layout {
            name: format!("fc{}", w),
            fields: vec![field("fc", 0, w)],
        };
        for a in 0u64..(1u64 << w) {
            for b in 0u64..(1u64 << w) {
                for sel in 0u64..2 {
                    let mut pa = [0u8; 16];
                    let mut pb = [0u8; 16];
                    write_field_value(&mut pa, &fld, a);
                    write_field_value(&mut pb, &fld, b);
                    let c = compose_structured(&layout, &pa, &pb, sel);
                    emit!(
                        out,
                        "cf {} {} {} {} {}",
                        w,
                        a,
                        b,
                        sel,
                        get_field_value(&c, &fld)
                    );
                }
            }
        }
    }

    // Randomised field-copy coverage for wider fields (9..32 bits), where the
    // mask/shift arithmetic differs from the exhaustive small-width sweep.
    for w in 9..33usize {
        let fld = field("cw", 0, w);
        let layout = V8Layout {
            name: format!("cw{}", w),
            fields: vec![field("cw", 0, w)],
        };
        let mask: u64 = if w >= 64 { u64::MAX } else { (1u64 << w) - 1 };
        for t in 0u32..200 {
            let mut s = (w as u32).wrapping_mul(1000).wrapping_add(t);
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            let a = (s as u64) & mask;
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            let b = (s as u64) & mask;
            let sel = (t % 2) as u64;
            let mut pa = [0u8; 16];
            let mut pb = [0u8; 16];
            write_field_value(&mut pa, &fld, a);
            write_field_value(&mut pb, &fld, b);
            let c = compose_structured(&layout, &pa, &pb, sel);
            emit!(
                out,
                "cfr {} {} {} {} {}",
                w,
                a,
                b,
                sel,
                get_field_value(&c, &fld)
            );
        }
    }
    if let Ok(path) = std::env::var("PARITY_OUT") {
        std::fs::write(&path, &out).expect("write parity vectors");
        println!(
            "parity vectors written to {}: {} lines",
            path,
            out.lines().count()
        );
    } else {
        println!(
            "parity vectors generated: {} lines (set PARITY_OUT to write them)",
            out.lines().count()
        );
    }
}
