use genoid::{dbkey_layout, validate_id, DistributedGenerator, HttpCounterAllocator, OsRng};
use std::io::{BufWriter, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: alloc_client <base-url> <node-id> <count>");
        std::process::exit(2);
    }
    let url = args[1].clone();
    let node = args[2].clone();
    let count: usize = args[3].parse().expect("count");
    let layout = dbkey_layout();
    let mut gen = loop {
        match HttpCounterAllocator::new(&url)
            .map(|c| c.with_timeout(Duration::from_secs(5)))
            .map_err(|e| e.to_string())
            .and_then(|client| {
                DistributedGenerator::new(layout.clone(), node.clone(), client, OsRng, 64, 60_000)
            }) {
            Ok(g) => break g,
            Err(e) => {
                eprintln!("alloc_client waiting for allocator: {e}");
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    };
    let stdout = std::io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    for _ in 0..count {
        let id = gen.next_id_at(now_ms()).expect("generate");
        assert!(validate_id(&id, &layout), "invalid id emitted: {id}");
        writeln!(out, "{id}").expect("write");
        out.flush().expect("flush");
    }
}
