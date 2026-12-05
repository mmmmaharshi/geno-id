//! HTTP allocator and multi-process chaos tests.
//!
//! The chaos test spawns this test binary as worker processes. Each worker
//! generates through the HTTP allocator, the parent kills the workers
//! mid-block, restarts one, and checks that no counter value is ever reused.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use genoid::{
    dbkey_layout, read_field_u64, serve_counter_allocator, uuid_to_bytes, validate_id,
    CounterAllocator, DistributedGenerator, FileStore, HttpCounterAllocator,
    InMemoryCounterAllocator, OsRng,
};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("genoid-{tag}-{}-{nanos}", std::process::id()))
}

fn start_server(
    store_path: &std::path::Path,
) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let layout = dbkey_layout();
    let allocator =
        Arc::new(InMemoryCounterAllocator::new(&layout, FileStore::new(store_path)).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let handle = std::thread::spawn(move || {
        serve_counter_allocator(listener, allocator, stop2);
    });
    (format!("http://127.0.0.1:{port}"), stop, handle)
}

fn stop_server(stop: &AtomicBool, handle: std::thread::JoinHandle<()>) {
    stop.store(true, Ordering::SeqCst);
    let _ = handle.join();
}

fn line_count(path: &std::path::Path) -> usize {
    match std::fs::File::open(path) {
        Ok(f) => BufReader::new(f).lines().count(),
        Err(_) => 0,
    }
}

fn wait_lines(path: &std::path::Path, at_least: usize, timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if line_count(path) >= at_least {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    line_count(path) >= at_least
}

#[test]
fn http_allocator_grants_disjoint_blocks_over_the_wire() {
    let dir = temp_dir("http-direct");
    std::fs::create_dir_all(&dir).unwrap();
    let (url, stop, handle) = start_server(&dir.join("alloc.bin"));
    let client = HttpCounterAllocator::new(&url).unwrap();

    let a = client.acquire("node-a", 1000, 1000, 10, 50).unwrap();
    let b = client.acquire("node-b", 1000, 1000, 10, 50).unwrap();
    assert_eq!(a.start, 0);
    assert_eq!(b.start, 10);
    assert!(client.validate(&a, 1000).unwrap());
    let renewed = client.renew(&a, 1040, 50).unwrap();
    assert_eq!(renewed.expires_at_ms, 1090);
    assert!(!client.validate(&b, 1055).unwrap());
    client.release(&b).unwrap();

    stop_server(&stop, handle);
    let _ = std::fs::remove_dir_all(&dir);
}

fn spawn_worker(node: &str, url: &str, out: &std::path::Path, tick: u64) -> Child {
    let exe = std::env::current_exe().unwrap();
    Command::new(exe)
        .args(["--exact", "child_worker", "--nocapture", "--test-threads=1"])
        .env("GENOID_CHILD_MODE", "1")
        .env("GENOID_CHILD_NODE", node)
        .env("GENOID_CHILD_URL", url)
        .env("GENOID_CHILD_OUT", out)
        .env("GENOID_CHILD_TICK", tick.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn worker")
}

fn kill_all(children: &mut [Child]) {
    for child in children.iter_mut() {
        let _ = child.kill();
    }
    for child in children.iter_mut() {
        let _ = child.wait();
    }
}

fn read_lines(path: &std::path::Path) -> Vec<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => text
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn tick_counter(id: &str) -> (u64, u64) {
    let layout = dbkey_layout();
    let b = uuid_to_bytes(id).unwrap();
    let ts = layout
        .fields
        .iter()
        .find(|f| f.name == "timestamp")
        .unwrap();
    let c = layout.fields.iter().find(|f| f.name == "counter").unwrap();
    (read_field_u64(&b, ts), read_field_u64(&b, c))
}

/// Worker entry point. The parent chaos test re-executes this binary with
/// GENOID_CHILD_MODE=1 and this exact test name, then kills the process.
#[test]
fn child_worker() {
    if std::env::var("GENOID_CHILD_MODE").ok().as_deref() != Some("1") {
        return;
    }
    let node = std::env::var("GENOID_CHILD_NODE").unwrap();
    let url = std::env::var("GENOID_CHILD_URL").unwrap();
    let out = std::env::var("GENOID_CHILD_OUT").unwrap();
    let tick: u64 = std::env::var("GENOID_CHILD_TICK")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1_700_000_000_000);

    let layout = dbkey_layout();
    let client = HttpCounterAllocator::new(&url)
        .unwrap()
        .with_timeout(Duration::from_secs(5));
    let mut gen = DistributedGenerator::new(layout, node, client, OsRng, 7, 60_000).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&out)
        .unwrap();
    loop {
        match gen.next_id_at(tick) {
            Ok(id) => {
                writeln!(file, "{id}").unwrap();
                file.flush().unwrap();
            }
            Err(e) => {
                eprintln!("worker error: {e}");
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn multi_process_chaos_never_reuses_a_counter() {
    if std::env::var("GENOID_CHILD_MODE").ok().as_deref() == Some("1") {
        return;
    }
    let dir = temp_dir("http-chaos");
    std::fs::create_dir_all(&dir).unwrap();
    let (url, stop, handle) = start_server(&dir.join("alloc.bin"));

    let tick = 1_700_000_000_000u64;
    let nodes = ["n0", "n1", "n2"];
    let mut children: Vec<Child> = Vec::new();
    let mut outs: Vec<std::path::PathBuf> = Vec::new();
    for node in nodes {
        let out = dir.join(format!("{node}.ids"));
        children.push(spawn_worker(node, &url, &out, tick));
        outs.push(out);
    }

    let mut ready = true;
    for out in &outs {
        ready &= wait_lines(out, 15, Duration::from_secs(60));
    }

    // Kill every worker mid-block, then restart n0 as a fresh process.
    kill_all(&mut children);
    let restart_out = dir.join("n0-restart.ids");
    let mut restarted = spawn_worker("n0", &url, &restart_out, tick);
    let restarted_ready = wait_lines(&restart_out, 8, Duration::from_secs(60));
    let _ = restarted.kill();
    let _ = restarted.wait();

    stop_server(&stop, handle);

    assert!(ready, "workers did not produce enough ids: {outs:?}");
    assert!(restarted_ready, "restarted worker did not produce ids");

    let layout = dbkey_layout();
    let mut all: Vec<String> = Vec::new();
    let mut per_node: Vec<Vec<String>> = vec![Vec::new(), Vec::new(), Vec::new()];
    for (i, out) in outs.iter().enumerate() {
        let lines = read_lines(out);
        assert!(!lines.is_empty(), "empty output for {:?}", out);
        per_node[i].extend(lines.iter().cloned());
        all.extend(lines);
    }
    let restart_lines = read_lines(&restart_out);
    assert!(!restart_lines.is_empty());
    per_node[0].extend(restart_lines.iter().cloned());
    all.extend(restart_lines);

    let unique: HashSet<&String> = all.iter().collect();
    assert_eq!(unique.len(), all.len(), "duplicate ids across processes");

    for id in &all {
        assert!(validate_id(id, &layout), "invalid id {id}");
    }
    for (node, ids) in per_node.iter().enumerate() {
        let mut prev: Option<(u64, u64)> = None;
        for id in ids {
            let cur = tick_counter(id);
            if let Some(p) = prev {
                assert!(
                    cur.0 > p.0 || (cur.0 == p.0 && cur.1 > p.1),
                    "node {node} went backwards: {p:?} -> {cur:?} ({id})"
                );
            }
            prev = Some(cur);
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}
