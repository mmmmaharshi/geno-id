//! HTTP lease service and client for counter allocation.
//!
//! The wire protocol is intentionally tiny JSON over HTTP/1.1. The server is
//! a thin front end over InMemoryCounterAllocator, so durability and fencing
//! semantics are exactly the allocator's; this module only moves them across
//! a process boundary.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::dist::{AllocError, CounterAllocator, DurableStore, InMemoryCounterAllocator, Lease};

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn lease_json(lease: &Lease) -> String {
    format!(
        "{{\"epoch\":{},\"node_id\":\"{}\",\"dimension\":\"{}\",\"tick\":{},\"start\":{},\"end_exclusive\":{},\"expires_at_ms\":{}}}",
        lease.epoch,
        esc(&lease.node_id),
        esc(&lease.dimension),
        lease.tick,
        lease.start,
        lease.end_exclusive,
        lease.expires_at_ms
    )
}

fn error_kind(e: &AllocError) -> &'static str {
    match e {
        AllocError::Stale => "stale",
        AllocError::Expired => "expired",
        AllocError::Invalid(_) => "invalid",
        AllocError::Store(_) => "store",
    }
}

fn error_body(e: &AllocError) -> String {
    format!(
        "{{\"ok\":false,\"error_kind\":\"{}\",\"message\":\"{}\"}}",
        error_kind(e),
        esc(&e.to_string())
    )
}

fn find_key(body: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let at = body.find(&needle)?;
    let rest = &body[at + needle.len()..];
    let colon = rest.find(':')?;
    Some(at + needle.len() + colon + 1)
}

fn parse_u128_at(body: &str, from: usize) -> Option<u128> {
    let rest = body[from..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn parse_u64(body: &str, key: &str) -> Option<u64> {
    let at = find_key(body, key)?;
    parse_u128_at(body, at)?.try_into().ok()
}

fn parse_u128(body: &str, key: &str) -> Option<u128> {
    let at = find_key(body, key)?;
    parse_u128_at(body, at)
}

fn parse_string(body: &str, key: &str) -> Option<String> {
    let at = find_key(body, key)?;
    let mut chars = body[at..].char_indices();
    let mut iter = None;
    for (_, c) in &mut chars {
        if c == '"' {
            iter = Some(chars.clone());
            break;
        }
        if !c.is_whitespace() {
            return None;
        }
    }
    let mut iter = iter?;
    let mut out = String::new();
    while let Some((_, c)) = iter.next() {
        match c {
            '"' => return Some(out),
            '\\' => {
                let (_, e) = iter.next()?;
                match e {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let hex: String = iter.by_ref().take(4).map(|(_, c)| c).collect();
                        let code = u32::from_str_radix(&hex, 16).ok()?;
                        out.push(char::from_u32(code)?);
                    }
                    other => out.push(other),
                }
            }
            c => out.push(c),
        }
    }
    None
}

fn parse_lease(body: &str) -> Option<Lease> {
    Some(Lease {
        epoch: parse_u64(body, "epoch")?,
        dimension: parse_string(body, "dimension").unwrap_or_default(),
        node_id: parse_string(body, "node_id")?,
        tick: parse_u64(body, "tick")?,
        start: parse_u128(body, "start")?,
        end_exclusive: parse_u128(body, "end_exclusive")?,
        expires_at_ms: parse_u64(body, "expires_at_ms")?,
    })
}

fn parse_bool(body: &str, key: &str) -> Option<bool> {
    let at = find_key(body, key)?;
    let rest = body[at..].trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn alloc_error_from_body(body: &str) -> AllocError {
    let kind = parse_string(body, "error_kind").unwrap_or_else(|| "store".into());
    let message = parse_string(body, "message").unwrap_or_else(|| body.to_string());
    match kind.as_str() {
        "stale" => AllocError::Stale,
        "expired" => AllocError::Expired,
        "invalid" => AllocError::Invalid(message),
        _ => AllocError::Store(message),
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(header_end) = find_header_end(&buf) {
                    let header = String::from_utf8_lossy(&buf[..header_end]).to_lowercase();
                    let mut len = 0usize;
                    for line in header.lines() {
                        if let Some(v) = line.strip_prefix("content-length:") {
                            len = v.trim().parse().unwrap_or(0);
                        }
                    }
                    if buf.len() >= header_end + 4 + len {
                        break;
                    }
                }
            }
            Err(_) => return None,
        }
    }
    let header_end = find_header_end(&buf)?;
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let _method = parts.next()?;
    let path = parts.next()?.to_string();
    let body = String::from_utf8_lossy(&buf[header_end + 4..]).to_string();
    Some((path, body))
}

fn write_response(stream: &mut TcpStream, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn handle_connection<S: DurableStore>(
    mut stream: TcpStream,
    allocator: Arc<InMemoryCounterAllocator<S>>,
) {
    let Some((path, body)) = read_request(&mut stream) else {
        return;
    };
    let response = match path.as_str() {
        "/acquire" => {
            let dimension = parse_string(&body, "dimension").unwrap_or_default();
            let node_id = parse_string(&body, "node_id");
            let tick = parse_u64(&body, "tick");
            let now = parse_u64(&body, "now_ms");
            let block = parse_u64(&body, "block_size");
            let ttl = parse_u64(&body, "ttl_ms");
            match (node_id, tick, now, block, ttl) {
                (Some(node), Some(t), Some(n), Some(b), Some(tt)) => {
                    match allocator.acquire_dimension(&dimension, &node, t, n, b, tt) {
                        Ok(lease) => format!("{{\"ok\":true,\"lease\":{}}}", lease_json(&lease)),
                        Err(e) => error_body(&e),
                    }
                }
                _ => error_body(&AllocError::Invalid("bad acquire request".into())),
            }
        }
        "/renew" => {
            let lease = parse_lease(&body);
            let now = parse_u64(&body, "now_ms");
            let ttl = parse_u64(&body, "ttl_ms");
            match (lease, now, ttl) {
                (Some(l), Some(n), Some(tt)) => match allocator.renew(&l, n, tt) {
                    Ok(lease) => format!("{{\"ok\":true,\"lease\":{}}}", lease_json(&lease)),
                    Err(e) => error_body(&e),
                },
                _ => error_body(&AllocError::Invalid("bad renew request".into())),
            }
        }
        "/validate" => {
            let lease = parse_lease(&body);
            let now = parse_u64(&body, "now_ms");
            match (lease, now) {
                (Some(l), Some(n)) => match allocator.validate(&l, n) {
                    Ok(valid) => format!("{{\"ok\":true,\"valid\":{valid}}}"),
                    Err(e) => error_body(&e),
                },
                _ => error_body(&AllocError::Invalid("bad validate request".into())),
            }
        }
        "/release" => {
            let lease = parse_lease(&body);
            match lease {
                Some(l) => match allocator.release(&l) {
                    Ok(()) => "{\"ok\":true}".to_string(),
                    Err(e) => error_body(&e),
                },
                _ => error_body(&AllocError::Invalid("bad release request".into())),
            }
        }
        _ => error_body(&AllocError::Invalid(format!("unknown path {path}"))),
    };
    write_response(&mut stream, &response);
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// Serve counter-allocation requests until `stop` is set.
pub fn serve_counter_allocator<S: DurableStore + 'static>(
    listener: TcpListener,
    allocator: Arc<InMemoryCounterAllocator<S>>,
    stop: Arc<AtomicBool>,
) {
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let alloc = allocator.clone();
                std::thread::spawn(move || handle_connection(stream, alloc));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => break,
        }
    }
}

enum CallOutcome {
    Application(AllocError),
    Transport(AllocError),
}

/// HTTP client for a remote counter allocator.
#[derive(Debug, Clone)]
pub struct HttpCounterAllocator {
    host_port: String,
    timeout: Duration,
}

impl HttpCounterAllocator {
    /// Create a client for a base URL such as http://127.0.0.1:8765.
    pub fn new(base_url: &str) -> Result<Self, AllocError> {
        let host = base_url
            .strip_prefix("http://")
            .ok_or_else(|| AllocError::Invalid("base url must start with http://".into()))?
            .trim_end_matches('/')
            .to_string();
        if host.is_empty() || host.contains('/') {
            return Err(AllocError::Invalid("base url must be host:port".into()));
        }
        host.to_socket_addrs()
            .map_err(|e| AllocError::Invalid(format!("bad allocator address: {e}")))?;
        Ok(Self {
            host_port: host,
            timeout: Duration::from_secs(10),
        })
    }

    /// Override the request timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Send one request. Never retried: a transport failure may arrive after the
    /// allocator applied the change, so replaying it could mint a second block.
    fn call(&self, path: &str, body: &str) -> Result<String, AllocError> {
        match self.call_once(path, body) {
            Ok(body) => Ok(body),
            Err(CallOutcome::Application(e)) | Err(CallOutcome::Transport(e)) => Err(e),
        }
    }

    /// Send a read-only request, retrying once on a transport failure.
    fn call_read(&self, path: &str, body: &str) -> Result<String, AllocError> {
        match self.call_once(path, body) {
            Ok(body) => Ok(body),
            Err(CallOutcome::Application(e)) => Err(e),
            Err(CallOutcome::Transport(_)) => match self.call_once(path, body) {
                Ok(body) => Ok(body),
                Err(CallOutcome::Application(e)) | Err(CallOutcome::Transport(e)) => Err(e),
            },
        }
    }

    fn call_once(&self, path: &str, body: &str) -> Result<String, CallOutcome> {
        let addr = self
            .host_port
            .to_socket_addrs()
            .map_err(|e| {
                CallOutcome::Transport(AllocError::Store(format!("resolve allocator: {e}")))
            })?
            .next()
            .ok_or_else(|| {
                CallOutcome::Transport(AllocError::Store(
                    "allocator address resolved to nothing".into(),
                ))
            })?;
        let mut stream = TcpStream::connect_timeout(&addr, self.timeout).map_err(|e| {
            CallOutcome::Transport(AllocError::Store(format!("connect allocator: {e}")))
        })?;
        let _ = stream.set_read_timeout(Some(self.timeout));
        let _ = stream.set_write_timeout(Some(self.timeout));
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.host_port,
            body.len(),
            body
        );
        stream.write_all(request.as_bytes()).map_err(|e| {
            CallOutcome::Transport(AllocError::Store(format!("write allocator request: {e}")))
        })?;
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).map_err(|e| {
            CallOutcome::Transport(AllocError::Store(format!("read allocator response: {e}")))
        })?;
        let text = String::from_utf8_lossy(&raw).to_string();
        let Some(header_end) = find_header_end(text.as_bytes()) else {
            return Err(CallOutcome::Transport(AllocError::Store(format!(
                "bad allocator response: {text}"
            ))));
        };
        let response_body = text[header_end + 4..].to_string();
        if parse_bool(&response_body, "ok") != Some(true) {
            if parse_string(&response_body, "error_kind").is_some() {
                return Err(CallOutcome::Application(alloc_error_from_body(
                    &response_body,
                )));
            }
            return Err(CallOutcome::Transport(AllocError::Store(format!(
                "bad allocator response: {response_body}"
            ))));
        }
        Ok(response_body)
    }
}

impl CounterAllocator for HttpCounterAllocator {
    fn acquire_dimension(
        &self,
        dimension: &str,
        node_id: &str,
        tick: u64,
        now_ms: u64,
        block_size: u64,
        ttl_ms: u64,
    ) -> Result<Lease, AllocError> {
        let body = format!(
            "{{\"dimension\":\"{}\",\"node_id\":\"{}\",\"tick\":{tick},\"now_ms\":{now_ms},\"block_size\":{block_size},\"ttl_ms\":{ttl_ms}}}",
            esc(dimension),
            esc(node_id)
        );
        let response = self.call("/acquire", &body)?;
        parse_lease(&response)
            .ok_or_else(|| AllocError::Store(format!("bad acquire response: {response}")))
    }

    fn renew(&self, lease: &Lease, now_ms: u64, ttl_ms: u64) -> Result<Lease, AllocError> {
        let body = format!(
            "{{\"lease\":{},\"now_ms\":{now_ms},\"ttl_ms\":{ttl_ms}}}",
            lease_json(lease)
        );
        let response = self.call("/renew", &body)?;
        parse_lease(&response)
            .ok_or_else(|| AllocError::Store(format!("bad renew response: {response}")))
    }

    fn validate(&self, lease: &Lease, now_ms: u64) -> Result<bool, AllocError> {
        let body = format!("{{\"lease\":{},\"now_ms\":{now_ms}}}", lease_json(lease));
        let response = self.call_read("/validate", &body)?;
        parse_bool(&response, "valid")
            .ok_or_else(|| AllocError::Store(format!("bad validate response: {response}")))
    }

    fn release(&self, lease: &Lease) -> Result<(), AllocError> {
        let body = format!("{{\"lease\":{}}}", lease_json(lease));
        self.call("/release", &body)?;
        Ok(())
    }
}
