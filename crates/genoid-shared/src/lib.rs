//! Shared helpers: seeded Mulberry32 RNG and the order-preserving thread-pool map.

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
    #[cfg(test)]
    fn next_u32_via_f64(&mut self) -> u32 {
        (self.next_f64() * 4_294_967_296.0) as u32
    }
}

pub fn map_pool<T, R, F>(items: &[T], f: F, max: usize) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T, usize) -> R + Sync + Send,
{
    let n = items.len();
    if n == 0 {
        return Vec::new();
    }
    let threads = max.max(1).min(n);
    let size = n.div_ceil(threads);
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for c in 0..threads {
            let start = c * size;
            let end = ((c + 1) * size).min(n);
            if start >= end {
                break;
            }
            let f = &f;
            let slice = &items[start..end];
            handles.push(s.spawn(move || {
                let mut v = Vec::with_capacity(slice.len());
                for (off, item) in slice.iter().enumerate() {
                    v.push(f(item, start + off));
                }
                v
            }));
        }
        let mut out = Vec::with_capacity(n);
        for h in handles {
            out.extend(h.join().unwrap());
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mulberry_deterministic() {
        let mut a = Mulberry32::new(42);
        let mut b = Mulberry32::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u32_via_f64(), b.next_u32_via_f64());
        }
    }
}

#[cfg(test)]
mod shared_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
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
        map_pool(
            &items,
            |_, _| {
                let c = a2.fetch_add(1, Ordering::SeqCst) + 1;
                let mut p = p2.load(Ordering::SeqCst);
                while c > p {
                    if p2
                        .compare_exchange(p, c, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
                    {
                        break;
                    }
                    p = p2.load(Ordering::SeqCst);
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
                a2.fetch_sub(1, Ordering::SeqCst);
            },
            4,
        );
        assert!(
            p2.load(Ordering::SeqCst) <= 4,
            "peak={}",
            p2.load(Ordering::SeqCst)
        );
    }
}
