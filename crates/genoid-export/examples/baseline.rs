use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::time::Instant;
use uuid::Uuid;

fn rate(name: &str, n: usize, mut f: impl FnMut()) {
    let t = Instant::now();
    for _ in 0..n {
        f();
    }
    let d = t.elapsed();
    println!("{name:22} {:>12.0} ops/s", n as f64 / d.as_secs_f64());
}

fn main() {
    let n = 500_000;
    let key = [7u8; 32];
    let data = [0xABu8; 64];
    rate("uuid v4", n, || {
        std::hint::black_box(Uuid::new_v4().to_string());
    });
    rate("genoid v4", n, || {
        std::hint::black_box(genoid::gen_v4_native());
    });
    rate("uuid v7", n, || {
        std::hint::black_box(Uuid::now_v7().to_string());
    });
    rate("genoid v7", n, || {
        std::hint::black_box(genoid::gen_v7());
    });
    rate("hmac-sha256 crate", n, || {
        let mut m = Hmac::<Sha256>::new_from_slice(&key).unwrap();
        m.update(&data);
        std::hint::black_box(m.finalize().into_bytes());
    });
    rate("genoid hmac_sha256", n, || {
        std::hint::black_box(genoid::hmac_sha256(&key, &data));
    });
}
