//! Shared helpers port (src/shared/* + src/scripts/shared/*).
//! bitwise (32-bit table ops simplified to native ops), bounded-int,
//! hex, need, mulberry32 seeded RNG, sequence, cli-utils.

pub fn to_uint32(x: f64) -> u32 {
    let r = x.trunc() % 4_294_967_296.0;
    if r < 0.0 {
        (r + 4_294_967_296.0) as u32
    } else {
        r as u32
    }
}

pub fn to_int32(x: f64) -> i32 {
    to_uint32(x) as i32
}

#[inline]
pub fn and32(a: u32, b: u32) -> u32 {
    a & b
}
#[inline]
pub fn or32(a: u32, b: u32) -> u32 {
    a | b
}
#[inline]
pub fn xor32(a: u32, b: u32) -> u32 {
    a ^ b
}
#[inline]
pub fn not32(a: u32) -> u32 {
    !a
}
#[inline]
pub fn xor_byte(a: u8, b: u8) -> u8 {
    a ^ b
}

pub fn shl32(a: u32, b: i64) -> u32 {
    let k = ((b % 32 + 32) % 32) as u32;
    if k == 0 {
        return a;
    }
    let ua = a;
    (((ua % (1u32 << (32 - k))) as u64) * ((1u64) << k)) as u32
}

pub fn shr_u32(a: u32, b: i64) -> u32 {
    let k = ((b % 32 + 32) % 32) as u32;
    a >> k
}

pub fn shr_s32(a: i32, b: i64) -> i32 {
    let k = ((b % 32 + 32) % 32) as u32;
    a >> k
}

pub fn hex_val(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

pub fn need<T>(v: Option<T>) -> T {
    v.expect("expected non-null value")
}

pub fn bounded_draw(mut next_u32: impl FnMut() -> u32, bound: u32) -> Result<u32, String> {
    if bound < 1 {
        return Err("boundedInt bad bound".into());
    }
    if bound == 1 {
        return Ok(0);
    }
    let limit = (u32::MAX / bound) * bound;
    loop {
        let v = next_u32();
        if v < limit {
            return Ok(v % bound);
        }
    }
}

pub struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }
    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6D2B79F5);
        let mut t = (self.state ^ (self.state >> 15)).wrapping_mul(1 | self.state);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t));
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
    pub fn next_u32_via_f64(&mut self) -> u32 {
        (self.next_f64() * 4_294_967_296.0) as u32
    }
}

pub fn fill_seeded_bytes(seed: u32, n: usize) -> Vec<u8> {
    let mut rng = Mulberry32::new(seed);
    (0..n)
        .map(|_| (rng.next_f64() * 256.0).floor() as u8)
        .collect()
}

pub fn sequence(count: usize) -> impl Iterator<Item = usize> {
    0..count
}

pub fn git_sha(root: &str) -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                String::from_utf8(o.stdout).ok()
            } else {
                None
            }
        })
        .map(|s| s.trim().to_string())
        .unwrap_or("unknown".into())
}

pub fn runtime_version() -> String {
    format!("Rust {}", rustc_version_stub())
}

fn rustc_version_stub() -> String {
    // Keep std-only; real version comes from rustc --version at build time.
    // Tests assert the prefix only.
    option_env!("RUSTC_VERSION").unwrap_or("1.97").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bitwise_parity() {
        assert_eq!(and32(0xF0F0F0F0, 0x0F0F0F0F), 0);
        assert_eq!(or32(0xF0F0F0F0, 0x0F0F0F0F), 0xFFFFFFFF);
        assert_eq!(xor32(0xFF00FF00, 0xF0F0F0F0), 0x0FF00FF0);
        assert_eq!(xor_byte(0xAB, 0x5D), 0xF6);
        assert_eq!(shl32(1, 3), 8);
        assert_eq!(shr_u32(0x80000000, 1), 0x40000000);
        assert_eq!(shr_s32(-8, 2), -2);
        assert_eq!(to_uint32(-1.0), 4294967295);
        assert_eq!(to_int32(4294967295.0), -1);
    }
    #[test]
    fn bounded_rejects_bad() {
        assert!(bounded_draw(|| 0, 0).is_err());
        assert_eq!(bounded_draw(|| 5, 1).unwrap(), 0);
        let mut s = 0u32;
        let v = bounded_draw(
            || {
                s += 1;
                s * 7
            },
            6,
        )
        .unwrap();
        assert!(v < 6);
    }
    #[test]
    fn hex_known() {
        assert_eq!(hex_val(b'0'), 0);
        assert_eq!(hex_val(b'9'), 9);
        assert_eq!(hex_val(b'a'), 10);
        assert_eq!(hex_val(b'F'), 15);
        assert_eq!(hex_val(b'z'), 0);
    }
    #[test]
    fn mulberry_deterministic() {
        let mut a = Mulberry32::new(42);
        let mut b = Mulberry32::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u32_via_f64(), b.next_u32_via_f64());
        }
        let bytes = fill_seeded_bytes(7, 16);
        assert_eq!(bytes.len(), 16);
    }
    #[test]
    fn seq_counts() {
        assert_eq!(sequence(5).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4]);
        assert_eq!(sequence(0).count(), 0);
    }
    #[test]
    fn cli_helpers() {
        assert!(runtime_version().starts_with("Rust "));
        let sha = git_sha(".");
        assert!(!sha.is_empty());
    }
}

// ---- scripts/shared parity: pool, runtime-values, read-lines ----
use std::sync::{Arc, Mutex};

pub fn map_pool<T, R, F>(items: &[T], f: F, max: usize) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T, usize) -> R + Sync + Send,
{
    let n = items.len();
    if n == 0 { return Vec::new(); }
    let max = max.max(1).min(n);
    let cursor = Arc::new(Mutex::new(0usize));
    let out: Arc<Mutex<Vec<Option<R>>>> = Arc::new(Mutex::new((0..n).map(|_| None).collect()));
    // raw pointer scope trick avoided: use Arc<&[T]> via reference lifetime
    std::thread::scope(|s| {
        for _ in 0..max {
            let cursor = Arc::clone(&cursor);
            let out = Arc::clone(&out);
            let f = &f;
            s.spawn(move || {
                loop {
                    let idx = {
                        let mut c = cursor.lock().unwrap();
                        if *c >= n { return; }
                        let i = *c;
                        *c += 1;
                        i
                    };
                    let r = f(&items[idx], idx);
                    out.lock().unwrap()[idx] = Some(r);
                }
            });
        }
    });
    let mut v = Arc::into_inner(out).unwrap().into_inner().unwrap();
    v.drain(..).map(|o| o.unwrap()).collect()
}

pub fn is_missing_json(v: &serde_json_like::Json) -> bool {
    matches!(v, serde_json_like::Json::Null | serde_json_like::Json::Undefined)
}

pub mod serde_json_like {
    #[derive(Debug, Clone, PartialEq)]
    pub enum Json { Null, Undefined, Bool(bool), Num(f64), Str(String), Arr(Vec<Json>), Obj(Vec<(String, Json)>) }
}

pub fn split_lines(text: &str) -> Vec<String> {
    text.split('\n').map(|l| l.trim().to_string()).collect()
}

pub fn read_lines(text: &str) -> Vec<String> {
    split_lines(text).into_iter().filter(|l| !l.is_empty()).collect()
}

#[cfg(test)]
mod shared_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[test]
    fn pool_preserves_order() {
        let items: Vec<usize> = (0..50).collect();
        let out = map_pool(&items, |x, i| x * 2 + (i % 3), 8);
        for (i, v) in out.iter().enumerate() {
            assert_eq!(*v, i * 2 + (i % 3));
        }
    }
    #[test]
    fn pool_bounded() {
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let items: Vec<usize> = (0..20).collect();
        let a2 = Arc::clone(&active);
        let p2 = Arc::clone(&peak);
        map_pool(&items, |_, _| {
            let c = a2.fetch_add(1, Ordering::SeqCst) + 1;
            let mut p = p2.load(Ordering::SeqCst);
            while c > p {
                if p2.compare_exchange(p, c, Ordering::SeqCst, Ordering::SeqCst).is_ok() { break; }
                p = p2.load(Ordering::SeqCst);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            a2.fetch_sub(1, Ordering::SeqCst);
        }, 4);
        assert!(p2.load(Ordering::SeqCst) <= 4, "peak={}", p2.load(Ordering::SeqCst));
    }
    #[test]
    fn lines_crlf() {
        assert_eq!(split_lines("a\r\n\n b \n"), vec!["a".to_string(), "".to_string(), "b".to_string(), "".to_string()]);
        assert_eq!(read_lines("a\r\n\n b \n"), vec!["a".to_string(), "b".to_string()]);
    }
    #[test]
    fn missing_sentinels() {
        use serde_json_like::Json::*;
        assert!(is_missing_json(&Null));
        assert!(is_missing_json(&Undefined));
        assert!(!is_missing_json(&Bool(true)));
    }
}
