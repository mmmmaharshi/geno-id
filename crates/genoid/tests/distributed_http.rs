//! HTTP allocator and multi-process chaos tests.
//!
//! The chaos test spawns this test binary as worker processes. Each worker
//! generates through the HTTP allocator, the parent kills the workers
//! mid-block, restarts one, and checks that no counter value is ever reused.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use genoid::{
    complete_layout, dbkey_layout, read_field_u64, serve_counter_allocator, uuid_to_bytes,
    validate_id, Constraint, CounterAllocator, DistributedGenerator, FieldType, FileStore,
    HttpCounterAllocator, InMemoryCounterAllocator, Lease, OsRng, V8Field, V8Layout,
};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("genoid-{tag}-{}-{nanos}", std::process::id()))
}

fn multi_layout() -> V8Layout {
    complete_layout(
        "two-counters",
        vec![
            V8Field {
                name: "timestamp".into(),
                start: 0,
                length: 48,
                ftype: FieldType::TimestampMs,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "c1".into(),
                start: 52,
                length: 8,
                ftype: FieldType::Counter,
                constraint: Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
            V8Field {
                name: "c2".into(),
                start: 66,
                length: 12,
                ftype: FieldType::Counter,
                constraint: Some(Constraint {
                    monotonic: true,
                    ..Default::default()
                }),
                value: None,
            },
        ],
    )
}

fn start_server_with_layout(
    layout: &V8Layout,
    store_path: &std::path::Path,
) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let allocator =
        Arc::new(InMemoryCounterAllocator::new(layout, FileStore::new(store_path)).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let handle = std::thread::spawn(move || {
        serve_counter_allocator(listener, allocator, stop2);
    });
    (format!("http://127.0.0.1:{port}"), stop, handle)
}

fn start_server(
    store_path: &std::path::Path,
) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    start_server_with_layout(&dbkey_layout(), store_path)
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

fn spawn_worker(node: &str, url: &str, out: &std::path::Path, tick: u64, layout: &str) -> Child {
    let exe = std::env::current_exe().unwrap();
    Command::new(exe)
        .args(["--exact", "child_worker", "--nocapture", "--test-threads=1"])
        .env("GENOID_CHILD_MODE", "1")
        .env("GENOID_CHILD_NODE", node)
        .env("GENOID_CHILD_URL", url)
        .env("GENOID_CHILD_OUT", out)
        .env("GENOID_CHILD_TICK", tick.to_string())
        .env("GENOID_CHILD_LAYOUT", layout)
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

    let layout = if std::env::var("GENOID_CHILD_LAYOUT").ok().as_deref() == Some("multi") {
        multi_layout()
    } else {
        dbkey_layout()
    };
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
        children.push(spawn_worker(node, &url, &out, tick, "dbkey"));
        outs.push(out);
    }

    let mut ready = true;
    for out in &outs {
        ready &= wait_lines(out, 15, Duration::from_secs(60));
    }

    // Kill every worker mid-block, then restart n0 as a fresh process.
    kill_all(&mut children);
    let restart_out = dir.join("n0-restart.ids");
    let mut restarted = spawn_worker("n0", &url, &restart_out, tick, "dbkey");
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

fn triple_of(layout: &V8Layout, id: &str) -> (u64, u64, u64) {
    let b = uuid_to_bytes(id).unwrap();
    let get =
        |name: &str| read_field_u64(&b, layout.fields.iter().find(|f| f.name == name).unwrap());
    (get("timestamp"), get("c1"), get("c2"))
}

#[test]
fn multi_process_chaos_multi_counter_never_reuses() {
    if std::env::var("GENOID_CHILD_MODE").ok().as_deref() == Some("1") {
        return;
    }
    let dir = temp_dir("http-chaos-multi");
    std::fs::create_dir_all(&dir).unwrap();
    let layout = multi_layout();
    let (url, stop, handle) = start_server_with_layout(&layout, &dir.join("alloc.bin"));

    let tick = 1_700_000_000_000u64;
    let mut children: Vec<Child> = Vec::new();
    let mut outs: Vec<std::path::PathBuf> = Vec::new();
    for node in ["m0", "m1"] {
        let out = dir.join(format!("{node}.ids"));
        children.push(spawn_worker(node, &url, &out, tick, "multi"));
        outs.push(out);
    }

    let mut ready = true;
    for out in &outs {
        ready &= wait_lines(out, 12, Duration::from_secs(60));
    }
    kill_all(&mut children);

    let restart_out = dir.join("m0-restart.ids");
    let mut restarted = spawn_worker("m0", &url, &restart_out, tick, "multi");
    let restarted_ready = wait_lines(&restart_out, 6, Duration::from_secs(60));
    let _ = restarted.kill();
    let _ = restarted.wait();
    stop_server(&stop, handle);

    assert!(ready, "workers did not produce enough ids: {outs:?}");
    assert!(restarted_ready, "restarted worker did not produce ids");

    let mut all: Vec<String> = Vec::new();
    let mut per_node: Vec<Vec<String>> = vec![Vec::new(), Vec::new()];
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
        let mut prev: Option<(u64, u64, u64)> = None;
        for id in ids {
            let cur = triple_of(&layout, id);
            if let Some(p) = prev {
                assert!(
                    cur > p,
                    "node {node} went backwards: {p:?} -> {cur:?} ({id})"
                );
            }
            prev = Some(cur);
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn json_u64(body: &str, key: &str) -> u64 {
    json_u128(body, key) as u64
}

fn json_u128(body: &str, key: &str) -> u128 {
    let needle = format!("\"{key}\":");
    let at = body.find(&needle).expect("key in lease json") + needle.len();
    let digits: String = body[at..]
        .chars()
        .skip_while(|c| *c == ' ')
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().expect("numeric lease field")
}

fn json_string(body: &str, key: &str) -> String {
    let needle = format!("\"{key}\":\"");
    let at = body.find(&needle).expect("string key in lease json") + needle.len();
    body[at..].chars().take_while(|c| *c != '"').collect()
}

fn exchange_with_real(real_addr: &str, req: &[u8]) -> Option<Vec<u8>> {
    for attempt in 0..5 {
        let Ok(mut real) = TcpStream::connect(real_addr) else {
            continue;
        };
        let _ = real.set_read_timeout(Some(Duration::from_secs(10)));
        if real.write_all(req).is_err() {
            continue;
        }
        let mut resp = Vec::new();
        if real.read_to_end(&mut resp).is_ok() && resp.windows(4).any(|w| w == b"\r\n\r\n") {
            return Some(resp);
        }
        if attempt < 4 {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    None
}

fn spawn_drop_first_acquire_proxy(
    real_url: &str,
    captured: Arc<Mutex<Option<Lease>>>,
) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let real_addr = real_url.strip_prefix("http://").unwrap().to_string();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let handle = std::thread::spawn(move || {
        let mut dropped = false;
        while !stop2.load(Ordering::SeqCst) {
            let Ok((mut client, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            let _ = client.set_read_timeout(Some(Duration::from_secs(10)));
            let mut req = Vec::new();
            let mut chunk = [0u8; 4096];
            let mut content_len: Option<usize> = None;
            loop {
                match client.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        req.extend_from_slice(&chunk[..n]);
                        if content_len.is_none() {
                            let text = String::from_utf8_lossy(&req).to_string();
                            for line in text.lines() {
                                if let Some(v) = line.to_lowercase().strip_prefix("content-length:")
                                {
                                    content_len = v.trim().parse().ok();
                                }
                            }
                        }
                        if let Some(cl) = content_len {
                            if let Some(he) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                                if req.len() >= he + 4 + cl {
                                    break;
                                }
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let request_text = String::from_utf8_lossy(&req).to_string();
            let is_acquire = request_text.contains("POST /acquire");
            let Some(resp) = exchange_with_real(&real_addr, &req) else {
                continue;
            };
            let resp_text = String::from_utf8_lossy(&resp).to_string();
            if is_acquire && !dropped {
                dropped = true;
                if let Some(body) = resp_text.split("\r\n\r\n").nth(1) {
                    let lease = Lease {
                        epoch: json_u64(body, "epoch"),
                        dimension: json_string(body, "dimension"),
                        node_id: json_string(body, "node_id"),
                        tick: json_u64(body, "tick"),
                        start: json_u128(body, "start"),
                        end_exclusive: json_u128(body, "end_exclusive"),
                        expires_at_ms: json_u64(body, "expires_at_ms"),
                    };
                    *captured.lock().unwrap() = Some(lease);
                }
                drop(client);
                continue;
            }
            let _ = client.write_all(&resp);
        }
    });
    (format!("http://127.0.0.1:{port}"), stop, handle)
}

#[test]
fn http_allocator_retry_after_dropped_response_does_not_double_lease() {
    let dir = temp_dir("http-retry");
    std::fs::create_dir_all(&dir).unwrap();
    let (real_url, stop, handle) = start_server(&dir.join("alloc.bin"));
    let captured: Arc<Mutex<Option<Lease>>> = Arc::new(Mutex::new(None));
    let (proxy_url, proxy_stop, proxy_handle) =
        spawn_drop_first_acquire_proxy(&real_url, captured.clone());

    let client = HttpCounterAllocator::new(&proxy_url).unwrap();
    let mut lease = None;
    for attempt in 0..5 {
        match client.acquire("node-flaky", 1000, 1000, 10, 50) {
            Ok(l) => {
                lease = Some(l);
                break;
            }
            Err(e @ genoid::AllocError::Store(_)) => {
                assert!(attempt < 4, "acquire kept failing at transport level: {e}");
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => panic!("unexpected acquire error: {e:?}"),
        }
    }
    let lease = lease.expect("acquire eventually succeeds");
    let lost = captured
        .lock()
        .unwrap()
        .clone()
        .expect("proxy captured the dropped first lease");

    assert!(lease.start >= lost.end_exclusive);
    assert!(lease.epoch > lost.epoch);

    let direct = HttpCounterAllocator::new(&real_url).unwrap();
    assert!(!direct.validate(&lost, 1000).unwrap());
    assert!(direct.validate(&lease, 1000).unwrap());
    client.release(&lease).unwrap();

    proxy_stop.store(true, Ordering::SeqCst);
    let _ = proxy_handle.join();
    stop_server(&stop, handle);
    let _ = std::fs::remove_dir_all(&dir);
}
