#![allow(deprecated)]
use genoid::{mask, seal, unmask, verify, FieldType, V8Field, V8Layout};
use std::time::Instant;

fn layout() -> V8Layout {
    let f = |name: &str, start: usize, length: usize, ftype: FieldType| V8Field {
        name: name.into(),
        start,
        length,
        ftype,
        constraint: None,
        value: None,
    };
    V8Layout {
        name: "crypto".into(),
        fields: vec![
            f("ra", 0, 32, FieldType::Random),
            f("rb", 32, 16, FieldType::Random),
            f("mac", 66, 32, FieldType::Mac),
            f("enc", 98, 30, FieldType::Encrypted),
        ],
    }
}

fn rate(name: &str, n: usize, mut f: impl FnMut()) {
    let t = Instant::now();
    for _ in 0..n {
        f();
    }
    let d = t.elapsed();
    println!("{name:10} {:>10.0} ops/s", n as f64 / d.as_secs_f64());
}

fn main() {
    let l = layout();
    let key = [7u8; 32];
    let id = genoid::gen_v4_native();
    let sealed = seal(&id, &l, &key).unwrap();
    let masked = mask(&id, &l, &key).unwrap();
    let n = 200_000;
    rate("seal", n, || {
        std::hint::black_box(seal(&id, &l, &key).unwrap());
    });
    rate("verify", n, || {
        std::hint::black_box(verify(&sealed, &l, &key).unwrap());
    });
    rate("mask", n, || {
        std::hint::black_box(mask(&id, &l, &key).unwrap());
    });
    rate("unmask", n, || {
        std::hint::black_box(unmask(&masked, &l, &key).unwrap());
    });
}
