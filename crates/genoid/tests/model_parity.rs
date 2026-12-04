use genoid::{
    compose_structured, copy_field, force_version_variant, get_field_value, scramble_byte,
    to_uuid_string, validate_layout, write_field_value, Constraint, FieldType, SeededRng, V8Field,
    V8Layout,
};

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
        println!("write {} {} {}", i, show(&dst3), g);
        println!("compose {} {}", i, show(&comp));
        let text = to_uuid_string(&dst3).replace("-", "");
        println!("hex {} {}", i, text);
        println!("scramble {} {}", i, scramble_byte(dst[0]));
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
                println!(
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
        println!("rng {} {}", idx, show(&buf));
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
        println!("layout {} {}", i, validate_layout(&l).is_ok());
    }
    let _ = Constraint::default();
}
