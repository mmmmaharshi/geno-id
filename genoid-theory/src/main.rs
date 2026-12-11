use genoid::hmac_sha256;
use serde_json::json;
use std::collections::HashSet;
use std::time::Instant;

const TUP: [(u8, u8); 8] = [
    (0, 0),
    (0, 1),
    (1, 0),
    (1, 2),
    (2, 1),
    (2, 3),
    (3, 2),
    (3, 3),
];
const KEY: &[u8] = b"genoid-theory-key";
const N: usize = 200_000;

fn mask(len: usize) -> u64 {
    if len >= 64 {
        u64::MAX
    } else {
        (1u64 << len) - 1
    }
}

fn bounded(n: u64) -> u64 {
    let zone = u64::MAX - (u64::MAX % n);
    loop {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).expect("entropy");
        let x = u64::from_le_bytes(b);
        if x < zone {
            return x % n;
        }
    }
}

fn write_bits(b: &mut [u8; 16], start: usize, len: usize, v: u64) {
    for i in 0..len {
        if (v >> (len - 1 - i)) & 1 == 1 {
            let p = start + i;
            b[p / 8] |= 1 << (7 - (p % 8));
        }
    }
}

fn read_bits(b: &[u8; 16], start: usize, len: usize) -> u64 {
    let mut v = 0u64;
    for i in 0..len {
        let p = start + i;
        v = (v << 1) | ((b[p / 8] >> (7 - (p % 8))) & 1) as u64;
    }
    v
}

fn rand_field(b: &mut [u8; 16], start: usize, len: usize) {
    let mut buf = [0u8; 8];
    getrandom::fill(&mut buf).expect("entropy");
    write_bits(b, start, len, u64::from_le_bytes(buf) & mask(len));
}

fn force(b: &mut [u8; 16]) {
    b[6] = (b[6] & 0x0f) | 0x80;
    b[8] = (b[8] & 0x3f) | 0x80;
}

fn clear_bits(b: &mut [u8; 16], start: usize, len: usize) {
    for i in 0..len {
        let p = start + i;
        b[p / 8] &= !(1 << (7 - (p % 8)));
    }
}

fn checksum(b: &[u8; 16]) -> u16 {
    let mut t = *b;
    clear_bits(&mut t, 8, 16);
    let tag = hmac_sha256(KEY, &t);
    u16::from_be_bytes([tag[0], tag[1]])
}

fn gen_id() -> [u8; 16] {
    let mut b = [0u8; 16];
    let j = bounded(TUP.len() as u64);
    let (a, c) = TUP[j as usize];
    write_bits(&mut b, 0, 4, a as u64);
    write_bits(&mut b, 4, 4, c as u64);
    rand_field(&mut b, 24, 24);
    rand_field(&mut b, 52, 12);
    rand_field(&mut b, 66, 62);
    force(&mut b);
    let tag = checksum(&b);
    write_bits(&mut b, 8, 16, tag as u64);
    b
}

fn verify(b: &[u8; 16]) -> bool {
    read_bits(b, 8, 16) == checksum(b) as u64
}

fn main() {
    let start = Instant::now();
    let ids: Vec<[u8; 16]> = (0..N).map(|_| gen_id()).collect();
    let gen_us = start.elapsed().as_micros();

    let start = Instant::now();
    let verified = ids.iter().filter(|b| verify(b)).count();
    let verify_us = start.elapsed().as_micros();

    let mut counts = [[0u64; 4]; 4];
    for b in &ids {
        counts[read_bits(b, 0, 4) as usize][read_bits(b, 4, 4) as usize] += 1;
    }
    let expected = N as f64 / TUP.len() as f64;
    let chi2: f64 = TUP
        .iter()
        .map(|(a, c)| {
            let o = counts[*a as usize][*c as usize] as f64;
            (o - expected).powi(2) / expected
        })
        .sum();

    let collisions = N - ids.iter().collect::<HashSet<_>>().len();

    let mut tamper_detected = 0usize;
    for i in 0..1000 {
        let mut b = ids[i % N];
        let p = 24 + (i * 37) % 100;
        let p = if p >= 48 && p < 52 { 24 } else if p >= 64 && p < 66 { 24 } else { p };
        b[p / 8] ^= 1 << (7 - (p % 8));
        if !verify(&b) {
            tamper_detected += 1;
        }
    }

    let forger_trials = 1_000_000usize;
    let mut forger_accepts = 0usize;
    for _ in 0..forger_trials {
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).expect("entropy");
        force(&mut b);
        write_bits(&mut b, 8, 16, bounded(1 << 16));
        if verify(&b) {
            forger_accepts += 1;
        }
    }

    let capacity = 3.0 + 98.0;
    let capacity_no_relation = 4.0 + 98.0;
    let capacity_no_checksum = 3.0 + 98.0 + 16.0;
    let doc = json!({
        "experiment": "genoid-theory-relational-derived",
        "n": N,
        "verified": verified,
        "tuple_chi2_df7": chi2,
        "tuple_counts": counts,
        "collisions": collisions,
        "tamper_trials": 1000,
        "tamper_detected": tamper_detected,
        "forger_trials": forger_trials,
        "forger_accepts": forger_accepts,
        "capacity_bits": capacity,
        "capacity_no_relation_bits": capacity_no_relation,
        "capacity_no_checksum_bits": capacity_no_checksum,
        "collision_50pct": 2f64.powf(capacity / 2.0),
        "forge_bound": 1.0 / 65536.0,
        "gen_us": gen_us,
        "verify_us": verify_us,
    });
    std::fs::create_dir_all("results").ok();
    std::fs::write(
        "results/genoid-theory.json",
        serde_json::to_string_pretty(&doc).unwrap() + "\n",
    )
    .unwrap();
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
    assert!(verified == N);
    assert!(chi2 < 24.32, "chi2 {chi2}");
    assert_eq!(collisions, 0);
    assert_eq!(tamper_detected, 1000);
    assert!(forger_accepts <= 40, "forger {forger_accepts}");
}
