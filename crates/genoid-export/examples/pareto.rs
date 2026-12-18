#![allow(deprecated)]
use genoid::{
    dbkey_layout, gen_structured_many_seeded_at, mask, DurableStore, FileStore, SeededRng,
    StructuredGenerator,
};
use genoid_export::{golden_seeded, pack_stream};
use std::time::Instant;

fn bench(mut f: impl FnMut() -> usize, reps: usize) -> f64 {
    let mut sink = 0usize;
    for _ in 0..reps / 10 {
        sink ^= f();
    }
    let t = Instant::now();
    for _ in 0..reps {
        sink ^= f();
    }
    let ns = t.elapsed().as_nanos() as f64 / reps as f64;
    std::hint::black_box(sink);
    ns
}

fn main() {
    let layout = dbkey_layout();
    let mut rng = SeededRng::new(1, 2);
    let ids = gen_structured_many_seeded_at(&layout, 2000, 1_700_000_000_000, &mut rng);

    let mut cur = 0usize;
    let pack_ns = {
        let mut out = Vec::with_capacity(1 << 20);
        bench(
            || {
                out.clear();
                let _ = pack_stream(
                    &mut || {
                        let s = ids[cur % ids.len()].clone();
                        cur += 1;
                        s
                    },
                    2000,
                    &mut out,
                );
                out.len()
            },
            100,
        ) / 2000.0
    };

    let golden_ns = bench(
        || golden_seeded("dbkey", 500, 0xDEADBEEF, 0x4F15F00D).len(),
        40,
    ) / 500.0;

    let mut gen = StructuredGenerator::new(layout.clone(), SeededRng::new(3, 4)).unwrap();
    let gen_ns = bench(|| gen.next_at(1_700_000_000_000).len(), 20_000);

    let key = [7u8; 32];
    let id = ids[0].clone();
    let enc_layout = genoid::complete_layout(
        "enc2",
        vec![
            genoid::V8Field {
                name: "ts".into(),
                start: 0,
                length: 48,
                ftype: genoid::FieldType::TimestampMs,
                constraint: None,
                value: None,
            },
            genoid::V8Field {
                name: "e1".into(),
                start: 52,
                length: 12,
                ftype: genoid::FieldType::Encrypted,
                constraint: None,
                value: None,
            },
            genoid::V8Field {
                name: "e2".into(),
                start: 66,
                length: 20,
                ftype: genoid::FieldType::Encrypted,
                constraint: None,
                value: None,
            },
            genoid::V8Field {
                name: "mac".into(),
                start: 86,
                length: 32,
                ftype: genoid::FieldType::Mac,
                constraint: None,
                value: None,
            },
        ],
    );
    let seal_id = genoid::seal(&id, &enc_layout, &key).unwrap();
    let mask_ns = bench(
        || {
            mask(&seal_id, &enc_layout, &key)
                .map(|s| s.len())
                .unwrap_or(0)
        },
        10_000,
    );

    let dir = std::env::temp_dir().join(format!("genoid-pareto-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let store = FileStore::new(dir.join("state.bin"));
    let save_ns = bench(
        || {
            store.save(&[7u8; 153]).unwrap();
            1
        },
        500,
    );

    println!("pack_stream    {pack_ns:8.2} ns/id");
    println!("golden_seeded  {golden_ns:8.2} ns/id");
    println!("generator      {gen_ns:8.2} ns/id");
    println!("mask           {mask_ns:8.2} ns/id");
    println!("store_save     {save_ns:8.2} ns/op");
    let _ = std::fs::remove_dir_all(&dir);
}
