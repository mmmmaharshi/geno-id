//! Distributed-safe generation: hybrid logical clock, crash-safe counter
//! leases, and a leased structured generator.

use std::collections::HashMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use crate::registry::layout_id;
use crate::rng::Entropy;
use crate::structured::{
    force_version_variant, repair_constraints_entropy, validate_layout, CompiledLayout, FieldType,
    V8Field, V8Layout,
};
use crate::{compose_structured_compiled, to_uuid_string, write_field_value};

const STATE_MAGIC: &[u8; 16] = b"GENOID-ALLOC-1\0\0";
const STATE_VERSION: u32 = 2;

/// A physical/logical timestamp from a hybrid logical clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HybridTimestamp {
    /// Physical millisecond component.
    pub physical_ms: u64,
    /// Logical component, incremented while the physical clock does not advance.
    pub logical: u32,
    /// Originating node.
    pub node_id: u16,
}

/// Hybrid logical clock.
///
/// The physical component never moves backwards for one clock instance, and
/// observing a remote timestamp moves the local clock past it.
#[derive(Debug, Clone)]
pub struct HybridLogicalClock {
    node_id: u16,
    physical_ms: u64,
    logical: u32,
}

impl HybridLogicalClock {
    /// Create a clock for one node.
    pub fn new(node_id: u16) -> Self {
        Self {
            node_id,
            physical_ms: 0,
            logical: 0,
        }
    }

    /// Current timestamp without advancing it.
    pub fn peek(&self) -> HybridTimestamp {
        HybridTimestamp {
            physical_ms: self.physical_ms,
            logical: self.logical,
            node_id: self.node_id,
        }
    }

    fn step(&mut self, physical_ms: u64) {
        if physical_ms > self.physical_ms {
            self.physical_ms = physical_ms;
            self.logical = 0;
        } else {
            match self.logical.checked_add(1) {
                Some(v) => self.logical = v,
                None => {
                    self.physical_ms = self.physical_ms.saturating_add(1);
                    self.logical = 0;
                }
            }
        }
    }

    /// Advance the clock at a wall-clock reading.
    pub fn tick(&mut self, now_ms: u64) -> HybridTimestamp {
        self.step(now_ms.max(self.physical_ms));
        self.peek()
    }

    /// Observe a remote timestamp and return the updated local timestamp.
    pub fn observe(&mut self, remote: &HybridTimestamp, now_ms: u64) -> HybridTimestamp {
        let physical = now_ms.max(self.physical_ms).max(remote.physical_ms);
        if physical > self.physical_ms && physical > remote.physical_ms {
            self.physical_ms = physical;
            self.logical = 0;
        } else if physical == self.physical_ms && physical == remote.physical_ms {
            self.logical = self.logical.max(remote.logical).saturating_add(1);
            if self.logical == 0 {
                self.physical_ms = self.physical_ms.saturating_add(1);
            }
        } else if physical == self.physical_ms {
            self.step(physical);
        } else {
            self.physical_ms = physical;
            self.logical = remote.logical.saturating_add(1);
            if self.logical == 0 {
                self.physical_ms = self.physical_ms.saturating_add(1);
            }
        }
        self.peek()
    }

    /// Move the physical component forward; used when an allocator is ahead.
    pub fn advance_to(&mut self, physical_ms: u64) {
        if physical_ms > self.physical_ms {
            self.physical_ms = physical_ms;
            self.logical = 0;
        }
    }
}

/// A fenced block of counter values for one tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    /// Per-node fencing sequence; reacquisition supersedes this node's older lease.
    pub epoch: u64,
    /// Owning node.
    pub node_id: String,
    /// Tick the block belongs to.
    pub tick: u64,
    /// First counter value in the block.
    pub start: u128,
    /// One past the last counter value in the block.
    pub end_exclusive: u128,
    /// Expiry in the allocator's millisecond clock domain.
    pub expires_at_ms: u64,
}

/// Source of truth for counter allocation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllocError {
    /// The lease is no longer the current lease for its node.
    Stale,
    /// The lease has expired.
    Expired,
    /// Invalid request.
    Invalid(String),
    /// Durable store failure.
    Store(String),
}

impl fmt::Display for AllocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stale => write!(f, "stale counter lease"),
            Self::Expired => write!(f, "counter lease expired"),
            Self::Invalid(msg) => write!(f, "invalid lease request: {msg}"),
            Self::Store(msg) => write!(f, "durable store: {msg}"),
        }
    }
}

impl std::error::Error for AllocError {}

/// Persistent bytes for allocator state. Implementations must make save()
/// durable before returning if the caller relies on crash safety.
pub trait DurableStore: Send + Sync {
    /// Load the last saved state, if any.
    fn load(&self) -> Result<Option<Vec<u8>>, AllocError>;
    /// Persist the complete encoded state.
    fn save(&self, bytes: &[u8]) -> Result<(), AllocError>;
}

/// In-memory durable store. Snapshot it to simulate a crash and restart.
#[derive(Default)]
pub struct MemoryStore {
    bytes: Mutex<Option<Vec<u8>>>,
}

impl MemoryStore {
    /// Create an empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a store from a previous snapshot.
    pub fn from_snapshot(bytes: Option<Vec<u8>>) -> Self {
        Self {
            bytes: Mutex::new(bytes),
        }
    }

    /// Snapshot the persisted bytes.
    pub fn snapshot(&self) -> Option<Vec<u8>> {
        self.bytes.lock().expect("store lock").clone()
    }
}

impl<S: DurableStore + ?Sized> DurableStore for Arc<S> {
    fn load(&self) -> Result<Option<Vec<u8>>, AllocError> {
        (**self).load()
    }
    fn save(&self, bytes: &[u8]) -> Result<(), AllocError> {
        (**self).save(bytes)
    }
}

impl DurableStore for MemoryStore {
    fn load(&self) -> Result<Option<Vec<u8>>, AllocError> {
        Ok(self.bytes.lock().expect("store lock").clone())
    }
    fn save(&self, bytes: &[u8]) -> Result<(), AllocError> {
        *self.bytes.lock().expect("store lock") = Some(bytes.to_vec());
        Ok(())
    }
}

/// File-backed durable store: write a sibling temp file, fsync, rename.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    /// Create a store at a file path.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Store path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl DurableStore for FileStore {
    fn load(&self) -> Result<Option<Vec<u8>>, AllocError> {
        match fs::read(&self.path) {
            Ok(bytes) if !bytes.is_empty() => Ok(Some(bytes)),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(AllocError::Store(e.to_string())),
        }
    }

    fn save(&self, bytes: &[u8]) -> Result<(), AllocError> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| AllocError::Store(e.to_string()))?;
            }
        }
        let tmp = self
            .path
            .with_extension(format!("tmp{}", std::process::id()));
        {
            let mut file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&tmp)
                .map_err(|e| AllocError::Store(e.to_string()))?;
            file.write_all(bytes)
                .map_err(|e| AllocError::Store(e.to_string()))?;
            file.sync_all()
                .map_err(|e| AllocError::Store(e.to_string()))?;
        }
        match fs::rename(&tmp, &self.path) {
            Ok(()) => Ok(()),
            Err(_) => {
                let _ = fs::remove_file(&self.path);
                fs::rename(&tmp, &self.path).map_err(|e| AllocError::Store(e.to_string()))
            }
        }
    }
}

/// Coordinates counter blocks for one layout.
pub trait CounterAllocator: Send + Sync {
    /// Acquire a block of counter values for one tick.
    fn acquire(
        &self,
        node_id: &str,
        tick: u64,
        now_ms: u64,
        block_size: u64,
        ttl_ms: u64,
    ) -> Result<Lease, AllocError>;
    /// Extend a live lease.
    fn renew(&self, lease: &Lease, now_ms: u64, ttl_ms: u64) -> Result<Lease, AllocError>;
    /// True when the lease is still the current, unexpired lease.
    fn validate(&self, lease: &Lease, now_ms: u64) -> Result<bool, AllocError>;
    /// Release a lease early.
    fn release(&self, lease: &Lease) -> Result<(), AllocError>;
}

#[derive(Debug, Clone, Default)]
struct AllocState {
    lease_seq: u64,
    next_tick: u64,
    next_counter: u128,
    leases: std::collections::BTreeMap<String, Lease>,
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn put_u128(out: &mut Vec<u8>, v: u128) {
    out.extend_from_slice(&((v >> 64) as u64).to_be_bytes());
    out.extend_from_slice(&(v as u64).to_be_bytes());
}

fn encode_state(layout_id: &[u8; 16], state: &AllocState) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(STATE_MAGIC);
    put_u32(&mut out, STATE_VERSION);
    out.extend_from_slice(layout_id);
    put_u64(&mut out, state.lease_seq);
    put_u64(&mut out, state.next_tick);
    put_u128(&mut out, state.next_counter);
    put_u32(&mut out, state.leases.len() as u32);
    for lease in state.leases.values() {
        put_u32(&mut out, lease.node_id.len() as u32);
        out.extend_from_slice(lease.node_id.as_bytes());
        put_u64(&mut out, lease.epoch);
        put_u64(&mut out, lease.tick);
        put_u128(&mut out, lease.start);
        put_u128(&mut out, lease.end_exclusive);
        put_u64(&mut out, lease.expires_at_ms);
    }
    out
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], AllocError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| AllocError::Store("state overflow".into()))?;
        if end > self.bytes.len() {
            return Err(AllocError::Store("truncated allocator state".into()));
        }
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }
    fn u32(&mut self) -> Result<u32, AllocError> {
        Ok(u32::from_be_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    fn u64(&mut self) -> Result<u64, AllocError> {
        Ok(u64::from_be_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }
    fn u128(&mut self) -> Result<u128, AllocError> {
        let hi = self.u64()? as u128;
        let lo = self.u64()? as u128;
        Ok((hi << 64) | lo)
    }
    fn done(&self) -> bool {
        self.pos == self.bytes.len()
    }
}

fn decode_state(bytes: &[u8], expected_layout_id: &[u8; 16]) -> Result<AllocState, AllocError> {
    let mut c = Cursor { bytes, pos: 0 };
    if c.take(STATE_MAGIC.len())? != STATE_MAGIC.as_slice() {
        return Err(AllocError::Store("bad allocator magic".into()));
    }
    if c.u32()? != STATE_VERSION {
        return Err(AllocError::Store("bad allocator version".into()));
    }
    let id: [u8; 16] = c.take(16)?.try_into().expect("16 bytes");
    if &id != expected_layout_id {
        return Err(AllocError::Store(
            "allocator state is for another layout".into(),
        ));
    }
    let lease_seq = c.u64()?;
    let next_tick = c.u64()?;
    let next_counter = c.u128()?;
    let count = c.u32()? as usize;
    let mut leases = std::collections::BTreeMap::new();
    for _ in 0..count {
        let len = c.u32()? as usize;
        let node_id = String::from_utf8(c.take(len)?.to_vec())
            .map_err(|_| AllocError::Store("bad node id encoding".into()))?;
        let lease = Lease {
            epoch: c.u64()?,
            node_id: node_id.clone(),
            tick: c.u64()?,
            start: c.u128()?,
            end_exclusive: c.u128()?,
            expires_at_ms: c.u64()?,
        };
        if leases.insert(node_id, lease).is_some() {
            return Err(AllocError::Store("duplicate lease node".into()));
        }
    }
    if !c.done() {
        return Err(AllocError::Store("trailing allocator state bytes".into()));
    }
    Ok(AllocState {
        lease_seq,
        next_tick,
        next_counter,
        leases,
    })
}

/// Crash-safe counter allocator backed by a durable store.
///
/// The candidate state is persisted before it becomes visible and before a
/// lease is returned. A crash therefore leaves either the old state or a
/// state whose next block starts after every returned block; gaps are safe,
/// reuse is not.
pub struct InMemoryCounterAllocator<S: DurableStore> {
    store: S,
    layout_id: [u8; 16],
    counter_max: u128,
    state: Mutex<AllocState>,
}

impl<S: DurableStore> InMemoryCounterAllocator<S> {
    /// Build an allocator for a layout with exactly one monotonic counter.
    pub fn new(layout: &V8Layout, store: S) -> Result<Self, AllocError> {
        validate_layout(layout).map_err(AllocError::Invalid)?;
        let counters: Vec<&V8Field> = layout
            .fields
            .iter()
            .filter(|f| {
                f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic)
            })
            .collect();
        let field = match counters.as_slice() {
            [one] => *one,
            [] => {
                return Err(AllocError::Invalid(
                    "distributed allocation needs one monotonic counter field".into(),
                ))
            }
            _ => {
                return Err(AllocError::Invalid(
                    "distributed allocation supports one counter field in v1".into(),
                ))
            }
        };
        let counter_max = if field.length >= 128 {
            u128::MAX
        } else {
            (1u128 << field.length) - 1
        };
        let id = layout_id(layout);
        let state = match store.load()? {
            Some(bytes) => decode_state(&bytes, &id)?,
            None => AllocState::default(),
        };
        if state.next_counter > counter_max + 1 {
            return Err(AllocError::Store(
                "persisted counter is out of range".into(),
            ));
        }
        Ok(Self {
            store,
            layout_id: id,
            counter_max,
            state: Mutex::new(state),
        })
    }

    /// Latest fencing sequence issued by this allocator.
    pub fn epoch(&self) -> u64 {
        self.state.lock().expect("allocator lock").lease_seq
    }

    fn persist(&self, state: &AllocState) -> Result<(), AllocError> {
        self.store.save(&encode_state(&self.layout_id, state))
    }

    fn persist_locked(&self, candidate: &AllocState) -> Result<(), AllocError> {
        self.persist(candidate)
    }
}

impl<A: CounterAllocator + ?Sized> CounterAllocator for Arc<A> {
    fn acquire(
        &self,
        node_id: &str,
        tick: u64,
        now_ms: u64,
        block_size: u64,
        ttl_ms: u64,
    ) -> Result<Lease, AllocError> {
        (**self).acquire(node_id, tick, now_ms, block_size, ttl_ms)
    }
    fn renew(&self, lease: &Lease, now_ms: u64, ttl_ms: u64) -> Result<Lease, AllocError> {
        (**self).renew(lease, now_ms, ttl_ms)
    }
    fn validate(&self, lease: &Lease, now_ms: u64) -> Result<bool, AllocError> {
        (**self).validate(lease, now_ms)
    }
    fn release(&self, lease: &Lease) -> Result<(), AllocError> {
        (**self).release(lease)
    }
}

impl<S: DurableStore> CounterAllocator for InMemoryCounterAllocator<S> {
    fn acquire(
        &self,
        node_id: &str,
        tick: u64,
        now_ms: u64,
        block_size: u64,
        ttl_ms: u64,
    ) -> Result<Lease, AllocError> {
        if node_id.is_empty() {
            return Err(AllocError::Invalid("node id must be non-empty".into()));
        }
        if block_size == 0 {
            return Err(AllocError::Invalid("block size must be positive".into()));
        }
        if ttl_ms == 0 {
            return Err(AllocError::Invalid("lease ttl must be positive".into()));
        }
        let mut guard = self.state.lock().expect("allocator lock");
        let mut candidate = guard.clone();
        candidate.leases.retain(|_, l| l.expires_at_ms > now_ms);
        let mut alloc_tick = tick.max(candidate.next_tick);
        let mut start = if alloc_tick == candidate.next_tick {
            candidate.next_counter
        } else {
            0
        };
        if start > self.counter_max {
            alloc_tick = alloc_tick
                .checked_add(1)
                .ok_or_else(|| AllocError::Invalid("tick overflow".into()))?;
            start = 0;
        }
        let limit = self.counter_max + 1;
        let end = start.saturating_add(block_size as u128).min(limit);
        if end <= start {
            return Err(AllocError::Invalid("counter range exhausted".into()));
        }
        let (next_tick, next_counter) = if end <= self.counter_max {
            (alloc_tick, end)
        } else {
            (
                alloc_tick
                    .checked_add(1)
                    .ok_or_else(|| AllocError::Invalid("tick overflow".into()))?,
                0,
            )
        };
        let epoch = candidate
            .lease_seq
            .checked_add(1)
            .ok_or_else(|| AllocError::Invalid("epoch overflow".into()))?;
        let expires_at_ms = now_ms
            .checked_add(ttl_ms)
            .ok_or_else(|| AllocError::Invalid("lease expiry overflow".into()))?;
        let lease = Lease {
            epoch,
            node_id: node_id.to_string(),
            tick: alloc_tick,
            start,
            end_exclusive: end,
            expires_at_ms,
        };
        candidate.lease_seq = epoch;
        candidate.next_tick = next_tick;
        candidate.next_counter = next_counter;
        candidate.leases.insert(node_id.to_string(), lease.clone());
        self.persist_locked(&candidate)?;
        *guard = candidate;
        Ok(lease)
    }

    fn renew(&self, lease: &Lease, now_ms: u64, ttl_ms: u64) -> Result<Lease, AllocError> {
        if ttl_ms == 0 {
            return Err(AllocError::Invalid("lease ttl must be positive".into()));
        }
        let mut guard = self.state.lock().expect("allocator lock");
        let current = guard
            .leases
            .get(&lease.node_id)
            .cloned()
            .ok_or(AllocError::Stale)?;
        if current.epoch != lease.epoch
            || current.tick != lease.tick
            || current.start != lease.start
            || current.end_exclusive != lease.end_exclusive
        {
            return Err(AllocError::Stale);
        }
        if current.expires_at_ms <= now_ms {
            return Err(AllocError::Expired);
        }
        let mut renewed = current.clone();
        renewed.expires_at_ms = now_ms
            .checked_add(ttl_ms)
            .ok_or_else(|| AllocError::Invalid("lease expiry overflow".into()))?;
        let mut candidate = guard.clone();
        candidate
            .leases
            .insert(renewed.node_id.clone(), renewed.clone());
        self.persist_locked(&candidate)?;
        *guard = candidate;
        Ok(renewed)
    }

    fn validate(&self, lease: &Lease, now_ms: u64) -> Result<bool, AllocError> {
        let guard = self.state.lock().expect("allocator lock");
        let Some(current) = guard.leases.get(&lease.node_id) else {
            return Ok(false);
        };
        Ok(current.epoch == lease.epoch
            && current.tick == lease.tick
            && current.start == lease.start
            && current.end_exclusive == lease.end_exclusive
            && now_ms < current.expires_at_ms)
    }

    fn release(&self, lease: &Lease) -> Result<(), AllocError> {
        let mut guard = self.state.lock().expect("allocator lock");
        let Some(current) = guard.leases.get(&lease.node_id) else {
            return Ok(());
        };
        if current.epoch != lease.epoch {
            return Err(AllocError::Stale);
        }
        let mut candidate = guard.clone();
        candidate.leases.remove(&lease.node_id);
        self.persist_locked(&candidate)?;
        *guard = candidate;
        Ok(())
    }
}

fn counter_field(layout: &V8Layout) -> Result<Option<&V8Field>, String> {
    let counters: Vec<&V8Field> = layout
        .fields
        .iter()
        .filter(|f| {
            f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic)
        })
        .collect();
    match counters.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        _ => Err("distributed generator supports one counter field in v1".into()),
    }
}

/// Generator whose monotonic counters come from a fenced lease.
///
/// A block is persisted by the allocator before any value in it is issued.
/// If the process crashes inside a block, the next block starts after the
/// persisted end, leaving a gap rather than reusing values. Values are
/// unique across nodes; per-node order is strict in (tick, counter).
pub struct DistributedGenerator<E: Entropy, A: CounterAllocator> {
    layout: V8Layout,
    compiled: CompiledLayout,
    counter: Option<V8Field>,
    entropy: E,
    allocator: Option<A>,
    node_id: String,
    block_size: u64,
    lease_ttl_ms: u64,
    hlc: HybridLogicalClock,
    lease: Option<Lease>,
    next_value: u128,
}

impl<E: Entropy, A: CounterAllocator> DistributedGenerator<E, A> {
    /// Build a leased generator. The allocator must be for the same layout.
    pub fn new(
        layout: V8Layout,
        node_id: impl Into<String>,
        allocator: A,
        entropy: E,
        block_size: u64,
        lease_ttl_ms: u64,
    ) -> Result<Self, String> {
        validate_layout(&layout)?;
        if block_size == 0 {
            return Err("block size must be positive".into());
        }
        if lease_ttl_ms == 0 {
            return Err("lease ttl must be positive".into());
        }
        let node_id = node_id.into();
        if node_id.is_empty() {
            return Err("node id must be non-empty".into());
        }
        if node_id.len() > u16::MAX as usize {
            return Err("node id is too long".into());
        }
        let compiled = CompiledLayout::new(&layout)?;
        let counter = counter_field(&layout)?.cloned();
        let allocator = if counter.is_some() {
            Some(allocator)
        } else {
            None
        };
        let digest = Sha256::digest(node_id.as_bytes());
        let hlc_node = u16::from_be_bytes([digest[0], digest[1]]);
        Ok(Self {
            layout,
            compiled,
            counter,
            entropy,
            allocator,
            node_id,
            block_size,
            lease_ttl_ms,
            hlc: HybridLogicalClock::new(hlc_node),
            lease: None,
            next_value: 0,
        })
    }

    /// Current lease, if any.
    pub fn lease(&self) -> Option<&Lease> {
        self.lease.as_ref()
    }

    /// Current hybrid timestamp.
    pub fn hybrid_now(&self) -> HybridTimestamp {
        self.hlc.peek()
    }

    /// Observe a remote hybrid timestamp.
    pub fn observe(&mut self, remote: &HybridTimestamp, now_ms: u64) -> HybridTimestamp {
        self.hlc.observe(remote, now_ms)
    }

    /// Read the declared fields of an ID.
    pub fn read(&self, id: &str) -> Result<HashMap<String, u128>, String> {
        crate::structured::read_structured_map(id, &self.layout)
    }

    fn ensure_lease(&mut self, effective_tick: u64) -> Result<(u64, u128), String> {
        if self.counter.is_none() {
            return Ok((effective_tick, 0));
        }
        let needs = match &self.lease {
            None => true,
            Some(l) => {
                self.next_value >= l.end_exclusive
                    || effective_tick > l.tick
                    || effective_tick >= l.expires_at_ms
            }
        };
        if needs {
            let node_id = self.node_id.clone();
            let block_size = self.block_size;
            let ttl = self.lease_ttl_ms;
            let lease = self
                .allocator
                .as_ref()
                .expect("counter layout has an allocator")
                .acquire(&node_id, effective_tick, effective_tick, block_size, ttl)
                .map_err(|e| e.to_string())?;
            self.next_value = lease.start;
            self.hlc.advance_to(lease.tick);
            self.lease = Some(lease);
        }
        let lease = self.lease.as_ref().expect("lease acquired");
        Ok((lease.tick, self.next_value))
    }

    /// Generate one ID at an explicit clock.
    pub fn next_at(&mut self, now_ms: u64) -> Result<[u8; 16], String> {
        let stamp = self.hlc.tick(now_ms);
        let (tick, counter) = self.ensure_lease(stamp.physical_ms)?;
        let write_typed = |bytes: &mut [u8]| {
            for f in &self.layout.fields {
                let value = match f.ftype {
                    FieldType::TimestampMs => Some(tick),
                    FieldType::TimestampUs => Some(tick.saturating_mul(1000)),
                    FieldType::Fixed => Some(f.value.unwrap_or(0)),
                    FieldType::Counter => Some(counter as u64),
                    _ => None,
                };
                if let Some(value) = value {
                    write_field_value(bytes, f, value);
                }
            }
        };
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        self.entropy.fill(&mut a);
        self.entropy.fill(&mut b);
        for parent in [&mut a, &mut b] {
            write_typed(parent);
            repair_constraints_entropy(&self.layout, parent, &mut self.entropy);
        }
        let mut sel = [0u8; 8];
        self.entropy.fill(&mut sel);
        let mut child =
            compose_structured_compiled(&self.compiled, &a, &b, u64::from_le_bytes(sel));
        repair_constraints_entropy(&self.layout, &mut child, &mut self.entropy);
        force_version_variant(&mut child);
        let b = child;
        self.next_value += 1;
        Ok(b)
    }

    /// Generate one UUID string at an explicit clock.
    pub fn next_id_at(&mut self, now_ms: u64) -> Result<String, String> {
        Ok(to_uuid_string(&self.next_at(now_ms)?))
    }

    /// Generate one UUID string at the host clock.
    pub fn next_id(&mut self) -> Result<String, String> {
        self.next_id_at(crate::generators::now_ms())
    }

    /// Release the current lease early.
    pub fn release(&mut self) -> Result<(), String> {
        if let (Some(allocator), Some(lease)) = (&self.allocator, &self.lease) {
            allocator.release(lease).map_err(|e| e.to_string())?;
        }
        self.lease = None;
        Ok(())
    }
}
