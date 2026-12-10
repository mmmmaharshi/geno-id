//! Distributed-safe generation: hybrid logical clock, crash-safe counter
//! leases, and a leased structured generator.

use std::collections::HashMap;
use std::fmt;
#[cfg(unix)]
use std::fs::File;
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
const STATE_VERSION: u32 = 3;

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

pub(crate) fn hlc_step(physical_ms: u64, logical: u32, at: u64) -> (u64, u32) {
    if at > physical_ms {
        (at, 0)
    } else {
        match logical.checked_add(1) {
            Some(v) => (physical_ms, v),
            None => (physical_ms.saturating_add(1), 0),
        }
    }
}

pub(crate) fn hlc_observe(
    local_phys: u64,
    local_log: u32,
    remote_phys: u64,
    remote_log: u32,
    now_ms: u64,
) -> (u64, u32) {
    let physical = now_ms.max(local_phys).max(remote_phys);
    if physical > local_phys && physical > remote_phys {
        (physical, 0)
    } else if physical == local_phys && physical == remote_phys {
        (local_phys, local_log.max(remote_log).saturating_add(1))
    } else if physical == local_phys {
        hlc_step(local_phys, local_log, physical)
    } else {
        (physical, remote_log.saturating_add(1))
    }
}

pub(crate) fn hlc_advance(physical_ms: u64, logical: u32, to: u64) -> (u64, u32) {
    if to > physical_ms {
        (to, 0)
    } else {
        (physical_ms, logical)
    }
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
        let (p, l) = hlc_step(self.physical_ms, self.logical, physical_ms);
        self.physical_ms = p;
        self.logical = l;
    }

    /// Advance the clock at a wall-clock reading.
    pub fn tick(&mut self, now_ms: u64) -> HybridTimestamp {
        self.step(now_ms.max(self.physical_ms));
        self.peek()
    }

    /// Observe a remote timestamp and return the updated local timestamp.
    pub fn observe(&mut self, remote: &HybridTimestamp, now_ms: u64) -> HybridTimestamp {
        let (p, l) = hlc_observe(
            self.physical_ms,
            self.logical,
            remote.physical_ms,
            remote.logical,
            now_ms,
        );
        self.physical_ms = p;
        self.logical = l;
        self.peek()
    }

    /// Move the physical component forward; used when an allocator is ahead.
    pub fn advance_to(&mut self, physical_ms: u64) {
        let (p, l) = hlc_advance(self.physical_ms, self.logical, physical_ms);
        self.physical_ms = p;
        self.logical = l;
    }
}

/// A fenced block of counter values for one tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lease {
    /// Per-node fencing sequence; reacquisition supersedes this node's older lease.
    pub epoch: u64,
    /// Counter field this block belongs to.
    pub dimension: String,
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

pub(crate) fn temp_path_for(path: &Path, pid: u32) -> PathBuf {
    path.with_extension(format!("tmp{pid}"))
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
        let tmp = temp_path_for(&self.path, std::process::id());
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
            Ok(()) => sync_parent_dir(&self.path),
            Err(_) => {
                let _ = fs::remove_file(&self.path);
                fs::rename(&tmp, &self.path).map_err(|e| AllocError::Store(e.to_string()))?;
                sync_parent_dir(&self.path)
            }
        }
    }
}

#[cfg(unix)]
fn sync_parent_dir(path: &Path) -> Result<(), AllocError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    File::open(parent)
        .and_then(|d| d.sync_all())
        .map_err(|e| AllocError::Store(e.to_string()))
}

#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) -> Result<(), AllocError> {
    Ok(())
}

/// Coordinates counter blocks for one layout.
pub trait CounterAllocator: Send + Sync {
    /// Acquire a block for one counter dimension. An empty dimension means
    /// the sole counter dimension, if the layout has exactly one.
    fn acquire_dimension(
        &self,
        dimension: &str,
        node_id: &str,
        tick: u64,
        now_ms: u64,
        block_size: u64,
        ttl_ms: u64,
    ) -> Result<Lease, AllocError>;
    /// Acquire a block from the sole counter dimension.
    fn acquire(
        &self,
        node_id: &str,
        tick: u64,
        now_ms: u64,
        block_size: u64,
        ttl_ms: u64,
    ) -> Result<Lease, AllocError> {
        self.acquire_dimension("", node_id, tick, now_ms, block_size, ttl_ms)
    }
    /// Extend a live lease.
    fn renew(&self, lease: &Lease, now_ms: u64, ttl_ms: u64) -> Result<Lease, AllocError>;
    /// True when the lease is still the current, unexpired lease.
    fn validate(&self, lease: &Lease, now_ms: u64) -> Result<bool, AllocError>;
    /// Release a lease early.
    fn release(&self, lease: &Lease) -> Result<(), AllocError>;
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DimensionState {
    pub(crate) lease_seq: u64,
    pub(crate) next_tick: u64,
    pub(crate) next_counter: u128,
    pub(crate) leases: std::collections::BTreeMap<String, Lease>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AllocState {
    pub(crate) dimensions: std::collections::BTreeMap<String, DimensionState>,
}

fn counter_maxima(
    layout: &V8Layout,
) -> Result<std::collections::BTreeMap<String, u128>, AllocError> {
    validate_layout(layout).map_err(AllocError::Invalid)?;
    let mut out = std::collections::BTreeMap::new();
    for f in &layout.fields {
        if f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic) {
            let max = if f.length >= 128 {
                u128::MAX
            } else {
                (1u128 << f.length) - 1
            };
            out.insert(f.name.clone(), max);
        }
    }
    if out.is_empty() {
        return Err(AllocError::Invalid(
            "distributed allocation needs a monotonic counter field".into(),
        ));
    }
    Ok(out)
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

pub(crate) fn u128_be(v: u128) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&((v >> 64) as u64).to_be_bytes());
    b[8..].copy_from_slice(&(v as u64).to_be_bytes());
    b
}

#[cfg(any(test, kani))]
pub(crate) fn lease_record_roundtrip<const N: usize>(
    node: &[u8],
    epoch: u64,
    tick: u64,
    start: u128,
    end_exclusive: u128,
    expires_at_ms: u64,
) {
    let mut buf = [0u8; N];
    let written = write_lease_record(
        &mut buf,
        node,
        epoch,
        tick,
        start,
        end_exclusive,
        expires_at_ms,
    );
    assert_eq!(written, lease_record_len(node.len()));
    let mut c = Cursor {
        bytes: &buf[..written],
        pos: 0,
    };
    assert_eq!(c.u32().unwrap() as usize, node.len());
    assert_eq!(c.take(node.len()).unwrap(), node);
    assert_eq!(c.u64().unwrap(), epoch);
    assert_eq!(c.u64().unwrap(), tick);
    assert_eq!(c.u128().unwrap(), start);
    assert_eq!(c.u128().unwrap(), end_exclusive);
    assert_eq!(c.u64().unwrap(), expires_at_ms);
    assert!(c.done());
}

#[cfg(kani)]
pub(crate) fn kani_lease_record_roundtrip() {
    let node: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let epoch: u64 = kani::any();
    let tick: u64 = kani::any();
    let start: u128 = kani::any();
    let end_exclusive: u128 = kani::any();
    let expires_at_ms: u64 = kani::any();
    lease_record_roundtrip::<64>(
        &node[..len],
        epoch,
        tick,
        start,
        end_exclusive,
        expires_at_ms,
    );
}

/// Crash points of `FileStore::save`, used by the Kani ordering proof.
#[cfg(any(test, kani))]
pub(crate) const OLD: u8 = 1;
#[cfg(any(test, kani))]
pub(crate) const NEW: u8 = 2;
#[cfg(any(test, kani))]
pub(crate) const MIXED: u8 = 4;

/// What a reader can observe after a crash at each step: the temp file is
/// written (0) and fsynced (1), renamed (2), then the parent directory is
/// fsynced (3).
#[cfg(any(test, kani))]
pub(crate) fn visible_after_crash(step: u8) -> u8 {
    match step {
        0 => OLD,
        1 => OLD | NEW,
        2 | 3 => NEW,
        _ => MIXED,
    }
}

pub(crate) fn lease_record_len(node_len: usize) -> usize {
    4 + node_len + 8 + 8 + 16 + 16 + 8
}

pub(crate) fn write_lease_record(
    buf: &mut [u8],
    node_id: &[u8],
    epoch: u64,
    tick: u64,
    start: u128,
    end_exclusive: u128,
    expires_at_ms: u64,
) -> usize {
    let len = lease_record_len(node_id.len());
    assert!(buf.len() >= len);
    let mut pos = 0;
    let mut put = |bytes: &[u8]| {
        buf[pos..pos + bytes.len()].copy_from_slice(bytes);
        pos += bytes.len();
    };
    put(&(node_id.len() as u32).to_be_bytes());
    put(node_id);
    put(&epoch.to_be_bytes());
    put(&tick.to_be_bytes());
    put(&u128_be(start));
    put(&u128_be(end_exclusive));
    put(&expires_at_ms.to_be_bytes());
    pos
}

pub(crate) fn dimension_header_len(name_len: usize) -> usize {
    4 + name_len + 8 + 8 + 16 + 4
}

pub(crate) fn write_dimension_header(
    buf: &mut [u8],
    name: &[u8],
    lease_seq: u64,
    next_tick: u64,
    next_counter: u128,
    lease_count: u32,
) -> usize {
    let len = dimension_header_len(name.len());
    assert!(buf.len() >= len);
    let mut pos = 0;
    let mut put = |bytes: &[u8]| {
        buf[pos..pos + bytes.len()].copy_from_slice(bytes);
        pos += bytes.len();
    };
    put(&(name.len() as u32).to_be_bytes());
    put(name);
    put(&lease_seq.to_be_bytes());
    put(&next_tick.to_be_bytes());
    put(&u128_be(next_counter));
    put(&lease_count.to_be_bytes());
    pos
}

#[cfg(any(test, kani))]
pub(crate) fn dimension_header_roundtrip<const N: usize>(
    name: &[u8],
    lease_seq: u64,
    next_tick: u64,
    next_counter: u128,
    lease_count: u32,
) {
    let mut buf = [0u8; N];
    let written = write_dimension_header(
        &mut buf,
        name,
        lease_seq,
        next_tick,
        next_counter,
        lease_count,
    );
    assert_eq!(written, dimension_header_len(name.len()));
    let mut c = Cursor {
        bytes: &buf[..written],
        pos: 0,
    };
    assert_eq!(c.u32().unwrap() as usize, name.len());
    assert_eq!(c.take(name.len()).unwrap(), name);
    assert_eq!(c.u64().unwrap(), lease_seq);
    assert_eq!(c.u64().unwrap(), next_tick);
    assert_eq!(c.u128().unwrap(), next_counter);
    assert_eq!(c.u32().unwrap(), lease_count);
    assert!(c.done());
}

#[cfg(kani)]
pub(crate) fn kani_dimension_header_roundtrip() {
    let name: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let lease_seq: u64 = kani::any();
    let next_tick: u64 = kani::any();
    let next_counter: u128 = kani::any();
    let lease_count: u32 = kani::any();
    dimension_header_roundtrip::<64>(
        &name[..len],
        lease_seq,
        next_tick,
        next_counter,
        lease_count,
    );
}

pub(crate) fn put_dimension(out: &mut Vec<u8>, name: &str, dim: &DimensionState) {
    let base = out.len();
    out.resize(base + dimension_header_len(name.len()), 0);
    let written = write_dimension_header(
        &mut out[base..],
        name.as_bytes(),
        dim.lease_seq,
        dim.next_tick,
        dim.next_counter,
        dim.leases.len() as u32,
    );
    debug_assert_eq!(written, dimension_header_len(name.len()));
}

pub(crate) fn put_lease(out: &mut Vec<u8>, lease: &Lease) {
    let base = out.len();
    out.resize(base + lease_record_len(lease.node_id.len()), 0);
    let written = write_lease_record(
        &mut out[base..],
        lease.node_id.as_bytes(),
        lease.epoch,
        lease.tick,
        lease.start,
        lease.end_exclusive,
        lease.expires_at_ms,
    );
    debug_assert_eq!(written, lease_record_len(lease.node_id.len()));
}

pub(crate) fn encode_state(layout_id: &[u8; 16], state: &AllocState) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    out.extend_from_slice(STATE_MAGIC);
    put_u32(&mut out, STATE_VERSION);
    out.extend_from_slice(layout_id);
    put_u32(&mut out, state.dimensions.len() as u32);
    for (name, dim) in &state.dimensions {
        put_dimension(&mut out, name, dim);
        for lease in dim.leases.values() {
            put_lease(&mut out, lease);
        }
    }
    out
}

pub(crate) struct Cursor<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) pos: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], AllocError> {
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
    pub(crate) fn u32(&mut self) -> Result<u32, AllocError> {
        Ok(u32::from_be_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    pub(crate) fn u64(&mut self) -> Result<u64, AllocError> {
        Ok(u64::from_be_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }
    pub(crate) fn u128(&mut self) -> Result<u128, AllocError> {
        let hi = self.u64()? as u128;
        let lo = self.u64()? as u128;
        Ok((hi << 64) | lo)
    }
    fn string(&mut self) -> Result<String, AllocError> {
        let len = self.u32()? as usize;
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| AllocError::Store("bad string encoding".into()))
    }
    pub(crate) fn done(&self) -> bool {
        self.pos == self.bytes.len()
    }
}

fn decode_lease(c: &mut Cursor<'_>, dimension: &str) -> Result<Lease, AllocError> {
    let node_id = c.string()?;
    Ok(Lease {
        epoch: c.u64()?,
        dimension: dimension.to_string(),
        node_id,
        tick: c.u64()?,
        start: c.u128()?,
        end_exclusive: c.u128()?,
        expires_at_ms: c.u64()?,
    })
}

pub(crate) fn decode_state(
    bytes: &[u8],
    expected_layout_id: &[u8; 16],
    maxima: &std::collections::BTreeMap<String, u128>,
) -> Result<AllocState, AllocError> {
    let mut c = Cursor { bytes, pos: 0 };
    if c.take(STATE_MAGIC.len())? != STATE_MAGIC.as_slice() {
        return Err(AllocError::Store("bad allocator magic".into()));
    }
    let version = c.u32()?;
    let id: [u8; 16] = c.take(16)?.try_into().expect("16 bytes");
    if &id != expected_layout_id {
        return Err(AllocError::Store(
            "allocator state is for another layout".into(),
        ));
    }
    let mut state = AllocState {
        dimensions: maxima
            .keys()
            .map(|k| (k.clone(), DimensionState::default()))
            .collect(),
    };
    match version {
        3 => {
            let count = c.u32()? as usize;
            for _ in 0..count {
                let name = c.string()?;
                if !maxima.contains_key(&name) {
                    return Err(AllocError::Store(format!(
                        "persisted state has unknown dimension {name}"
                    )));
                }
                let lease_seq = c.u64()?;
                let next_tick = c.u64()?;
                let next_counter = c.u128()?;
                let lease_count = c.u32()? as usize;
                let mut leases = std::collections::BTreeMap::new();
                for _ in 0..lease_count {
                    let lease = decode_lease(&mut c, &name)?;
                    if leases.insert(lease.node_id.clone(), lease).is_some() {
                        return Err(AllocError::Store("duplicate lease node".into()));
                    }
                }
                state.dimensions.insert(
                    name,
                    DimensionState {
                        lease_seq,
                        next_tick,
                        next_counter,
                        leases,
                    },
                );
            }
        }
        2 => {
            // Version 2 persisted one dimension without naming it. It can only
            // be migrated when the layout still has exactly one counter.
            if maxima.len() != 1 {
                return Err(AllocError::Store(
                    "version 2 allocator state cannot migrate to multiple counters".into(),
                ));
            }
            let dimension = maxima.keys().next().expect("one dimension").clone();
            let lease_seq = c.u64()?;
            let next_tick = c.u64()?;
            let next_counter = c.u128()?;
            let count = c.u32()? as usize;
            let mut leases = std::collections::BTreeMap::new();
            for _ in 0..count {
                let lease = decode_lease(&mut c, &dimension)?;
                if leases.insert(lease.node_id.clone(), lease).is_some() {
                    return Err(AllocError::Store("duplicate lease node".into()));
                }
            }
            state.dimensions.insert(
                dimension,
                DimensionState {
                    lease_seq,
                    next_tick,
                    next_counter,
                    leases,
                },
            );
        }
        _ => return Err(AllocError::Store("bad allocator version".into())),
    }
    if !c.done() {
        return Err(AllocError::Store("trailing allocator state bytes".into()));
    }
    for (name, dim) in &state.dimensions {
        let max = maxima[name];
        if dim.next_counter > max + 1 {
            return Err(AllocError::Store(format!(
                "persisted counter for {name} is out of range"
            )));
        }
    }
    Ok(state)
}
/// Crash-safe counter allocator backed by a durable store.
///
/// The candidate state is persisted before it becomes visible and before a
/// lease is returned. A crash therefore leaves either the old state or a
/// state whose next block starts after every returned block; gaps are safe,
/// reuse is not. Every monotonic counter field is an independent dimension
/// with its own allocation pointer and lease table in the same durable state.
pub struct InMemoryCounterAllocator<S: DurableStore> {
    store: S,
    layout_id: [u8; 16],
    maxima: std::collections::BTreeMap<String, u128>,
    state: Mutex<AllocState>,
}

impl<S: DurableStore> InMemoryCounterAllocator<S> {
    /// Build an allocator for every monotonic counter in a layout.
    pub fn new(layout: &V8Layout, store: S) -> Result<Self, AllocError> {
        let maxima = counter_maxima(layout)?;
        let id = layout_id(layout);
        let state = match store.load()? {
            Some(bytes) => decode_state(&bytes, &id, &maxima)?,
            None => AllocState {
                dimensions: maxima
                    .keys()
                    .map(|k| (k.clone(), DimensionState::default()))
                    .collect(),
            },
        };
        Ok(Self {
            store,
            layout_id: id,
            maxima,
            state: Mutex::new(state),
        })
    }

    /// Counter dimension names known to this allocator.
    pub fn dimensions(&self) -> Vec<String> {
        self.maxima.keys().cloned().collect()
    }

    /// Latest fencing sequence issued in any dimension.
    pub fn epoch(&self) -> u64 {
        self.state
            .lock()
            .expect("allocator lock")
            .dimensions
            .values()
            .map(|d| d.lease_seq)
            .max()
            .unwrap_or(0)
    }

    fn resolve_dimension(&self, dimension: &str) -> Result<String, AllocError> {
        if dimension.is_empty() {
            return match self.maxima.keys().collect::<Vec<_>>().as_slice() {
                [only] => Ok((*only).clone()),
                _ => Err(AllocError::Invalid(
                    "dimension is required for a multi-counter layout".into(),
                )),
            };
        }
        if self.maxima.contains_key(dimension) {
            Ok(dimension.to_string())
        } else {
            Err(AllocError::Invalid(format!(
                "unknown counter dimension {dimension}"
            )))
        }
    }

    fn persist(&self, state: &AllocState) -> Result<(), AllocError> {
        self.store.save(&encode_state(&self.layout_id, state))
    }

    fn persist_locked(&self, candidate: &AllocState) -> Result<(), AllocError> {
        self.persist(candidate)
    }
}

impl<A: CounterAllocator + ?Sized> CounterAllocator for Arc<A> {
    fn acquire_dimension(
        &self,
        dimension: &str,
        node_id: &str,
        tick: u64,
        now_ms: u64,
        block_size: u64,
        ttl_ms: u64,
    ) -> Result<Lease, AllocError> {
        (**self).acquire_dimension(dimension, node_id, tick, now_ms, block_size, ttl_ms)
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

pub(crate) type AllocTransition = ((u64, u128, u128), (u64, u128));

pub(crate) fn lease_matches(current: &Lease, presented: &Lease) -> bool {
    current.epoch == presented.epoch
        && current.tick == presented.tick
        && current.start == presented.start
        && current.end_exclusive == presented.end_exclusive
}

pub(crate) fn renew_transition(
    current_expires: u64,
    now_ms: u64,
    ttl_ms: u64,
) -> Result<u64, AllocError> {
    if current_expires <= now_ms {
        return Err(AllocError::Expired);
    }
    now_ms
        .checked_add(ttl_ms)
        .ok_or_else(|| AllocError::Invalid("lease expiry overflow".into()))
}

pub(crate) fn alloc_transition(
    counter_max: u128,
    next_tick: u64,
    next_counter: u128,
    req_tick: u64,
    block_size: u64,
) -> Result<AllocTransition, AllocError> {
    let mut alloc_tick = req_tick.max(next_tick);
    let mut start = if alloc_tick == next_tick {
        next_counter
    } else {
        0
    };
    if start > counter_max {
        alloc_tick = alloc_tick
            .checked_add(1)
            .ok_or_else(|| AllocError::Invalid("tick overflow".into()))?;
        start = 0;
    }
    let limit = counter_max + 1;
    let end = start.saturating_add(block_size as u128).min(limit);
    if end <= start {
        return Err(AllocError::Invalid("counter range exhausted".into()));
    }
    let next = if end <= counter_max {
        (alloc_tick, end)
    } else {
        (
            alloc_tick
                .checked_add(1)
                .ok_or_else(|| AllocError::Invalid("tick overflow".into()))?,
            0,
        )
    };
    Ok(((alloc_tick, start, end), next))
}

impl<S: DurableStore> CounterAllocator for InMemoryCounterAllocator<S> {
    fn acquire_dimension(
        &self,
        dimension: &str,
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
        let dimension = self.resolve_dimension(dimension)?;
        let counter_max = self.maxima[&dimension];
        let mut guard = self.state.lock().expect("allocator lock");
        let mut candidate = guard.clone();
        let dim = candidate.dimensions.entry(dimension.clone()).or_default();
        dim.leases.retain(|_, l| l.expires_at_ms > now_ms);
        let ((alloc_tick, start, end), (next_tick, next_counter)) = alloc_transition(
            counter_max,
            dim.next_tick,
            dim.next_counter,
            tick,
            block_size,
        )?;
        let epoch = dim
            .lease_seq
            .checked_add(1)
            .ok_or_else(|| AllocError::Invalid("epoch overflow".into()))?;
        let expires_at_ms = now_ms
            .checked_add(ttl_ms)
            .ok_or_else(|| AllocError::Invalid("lease expiry overflow".into()))?;
        let lease = Lease {
            epoch,
            dimension: dimension.clone(),
            node_id: node_id.to_string(),
            tick: alloc_tick,
            start,
            end_exclusive: end,
            expires_at_ms,
        };
        dim.lease_seq = epoch;
        dim.next_tick = next_tick;
        dim.next_counter = next_counter;
        dim.leases.insert(node_id.to_string(), lease.clone());
        self.persist_locked(&candidate)?;
        *guard = candidate;
        Ok(lease)
    }

    fn renew(&self, lease: &Lease, now_ms: u64, ttl_ms: u64) -> Result<Lease, AllocError> {
        if ttl_ms == 0 {
            return Err(AllocError::Invalid("lease ttl must be positive".into()));
        }
        let dimension = self.resolve_dimension(&lease.dimension)?;
        let mut guard = self.state.lock().expect("allocator lock");
        let current = guard
            .dimensions
            .get(&dimension)
            .and_then(|d| d.leases.get(&lease.node_id))
            .cloned()
            .ok_or(AllocError::Stale)?;
        if !lease_matches(&current, lease) {
            return Err(AllocError::Stale);
        }
        let mut renewed = current.clone();
        renewed.expires_at_ms = renew_transition(current.expires_at_ms, now_ms, ttl_ms)?;
        let mut candidate = guard.clone();
        candidate
            .dimensions
            .get_mut(&dimension)
            .expect("dimension exists")
            .leases
            .insert(renewed.node_id.clone(), renewed.clone());
        self.persist_locked(&candidate)?;
        *guard = candidate;
        Ok(renewed)
    }

    fn validate(&self, lease: &Lease, now_ms: u64) -> Result<bool, AllocError> {
        let Ok(dimension) = self.resolve_dimension(&lease.dimension) else {
            return Ok(false);
        };
        let guard = self.state.lock().expect("allocator lock");
        let Some(current) = guard
            .dimensions
            .get(&dimension)
            .and_then(|d| d.leases.get(&lease.node_id))
        else {
            return Ok(false);
        };
        Ok(lease_matches(current, lease) && now_ms < current.expires_at_ms)
    }

    fn release(&self, lease: &Lease) -> Result<(), AllocError> {
        let dimension = self.resolve_dimension(&lease.dimension)?;
        let mut guard = self.state.lock().expect("allocator lock");
        let Some(current) = guard
            .dimensions
            .get(&dimension)
            .and_then(|d| d.leases.get(&lease.node_id))
            .cloned()
        else {
            return Ok(());
        };
        if current.epoch != lease.epoch {
            return Err(AllocError::Stale);
        }
        let mut candidate = guard.clone();
        candidate
            .dimensions
            .get_mut(&dimension)
            .expect("dimension exists")
            .leases
            .remove(&lease.node_id);
        self.persist_locked(&candidate)?;
        *guard = candidate;
        Ok(())
    }
}
fn counter_fields_dist(layout: &V8Layout) -> Vec<V8Field> {
    layout
        .fields
        .iter()
        .filter(|f| {
            f.ftype == FieldType::Counter && f.constraint.as_ref().is_some_and(|c| c.monotonic)
        })
        .cloned()
        .collect()
}

/// Generator whose monotonic counters come from fenced leases.
///
/// A block is persisted by the allocator before any value in it is issued.
/// If the process crashes inside a block, the next block starts after the
/// persisted end, leaving a gap rather than reusing values. Every counter
/// dimension gets its own disjoint range; all leases used for one ID are
/// aligned to a single tick before anything is emitted.
pub struct DistributedGenerator<E: Entropy, A: CounterAllocator> {
    layout: V8Layout,
    compiled: CompiledLayout,
    counters: Vec<V8Field>,
    entropy: E,
    allocator: Option<A>,
    node_id: String,
    block_size: u64,
    lease_ttl_ms: u64,
    hlc: HybridLogicalClock,
    leases: Vec<Option<Lease>>,
    next_values: Vec<u128>,
}

impl<E: Entropy, A: CounterAllocator> DistributedGenerator<E, A> {
    /// Build a leased generator. The allocator must cover every counter
    /// dimension in the layout.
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
        let counters = counter_fields_dist(&layout);
        let allocator = if counters.is_empty() {
            None
        } else {
            Some(allocator)
        };
        let digest = Sha256::digest(node_id.as_bytes());
        let hlc_node = u16::from_be_bytes([digest[0], digest[1]]);
        let n = counters.len();
        Ok(Self {
            layout,
            compiled,
            counters,
            entropy,
            allocator,
            node_id,
            block_size,
            lease_ttl_ms,
            hlc: HybridLogicalClock::new(hlc_node),
            leases: vec![None; n],
            next_values: vec![0; n],
        })
    }

    /// Counter fields coordinated by this generator, in layout order.
    pub fn counters(&self) -> &[V8Field] {
        &self.counters
    }

    /// Current leases, aligned with counters().
    pub fn leases(&self) -> &[Option<Lease>] {
        &self.leases
    }

    /// First current lease, if any.
    pub fn lease(&self) -> Option<&Lease> {
        self.leases.iter().find_map(|l| l.as_ref())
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

    fn ensure_leases(&mut self, effective_tick: u64) -> Result<(u64, Vec<u128>), String> {
        if self.counters.is_empty() {
            return Ok((effective_tick, Vec::new()));
        }
        for _ in 0..100 {
            let target = self
                .leases
                .iter()
                .filter_map(|l| l.as_ref().map(|l| l.tick))
                .fold(effective_tick, u64::max);
            for i in 0..self.counters.len() {
                let needs = match &self.leases[i] {
                    None => true,
                    Some(l) => {
                        self.next_values[i] >= l.end_exclusive
                            || target > l.tick
                            || target >= l.expires_at_ms
                    }
                };
                if needs {
                    let dimension = self.counters[i].name.clone();
                    let node_id = self.node_id.clone();
                    let lease = self
                        .allocator
                        .as_ref()
                        .expect("counter layout has an allocator")
                        .acquire_dimension(
                            &dimension,
                            &node_id,
                            target,
                            effective_tick,
                            self.block_size,
                            self.lease_ttl_ms,
                        )
                        .map_err(|e| e.to_string())?;
                    self.next_values[i] = lease.start;
                    self.leases[i] = Some(lease);
                }
            }
            let aligned = self
                .leases
                .iter()
                .map(|l| l.as_ref().expect("lease acquired").tick)
                .max()
                .unwrap_or(target);
            if self
                .leases
                .iter()
                .all(|l| l.as_ref().expect("lease acquired").tick == aligned)
            {
                self.hlc.advance_to(aligned);
                return Ok((aligned, self.next_values.clone()));
            }
        }
        Err("could not align counter leases to one tick".into())
    }

    /// Generate one ID at an explicit clock.
    pub fn next_at(&mut self, now_ms: u64) -> Result<[u8; 16], String> {
        let stamp = self.hlc.tick(now_ms);
        let (tick, values) = self.ensure_leases(stamp.physical_ms)?;
        let write_typed = |bytes: &mut [u8]| {
            for f in &self.layout.fields {
                let value = match f.ftype {
                    FieldType::TimestampMs => Some(tick),
                    FieldType::TimestampUs => Some(tick.saturating_mul(1000)),
                    FieldType::Fixed => Some(f.value.unwrap_or(0)),
                    FieldType::Counter => self
                        .counters
                        .iter()
                        .position(|c| c.name == f.name)
                        .map(|i| values[i] as u64),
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
        for v in &mut self.next_values {
            *v += 1;
        }
        Ok(child)
    }

    /// Generate one UUID string at an explicit clock.
    pub fn next_id_at(&mut self, now_ms: u64) -> Result<String, String> {
        Ok(to_uuid_string(&self.next_at(now_ms)?))
    }

    /// Generate one UUID string at the host clock.
    pub fn next_id(&mut self) -> Result<String, String> {
        self.next_id_at(crate::generators::now_ms())
    }

    /// Release the current leases early.
    pub fn release(&mut self) -> Result<(), String> {
        let leases: Vec<Lease> = self.leases.iter().filter_map(|l| l.clone()).collect();
        if let Some(allocator) = &self.allocator {
            for lease in &leases {
                allocator.release(lease).map_err(|e| e.to_string())?;
            }
        }
        self.leases.iter_mut().for_each(|l| *l = None);
        Ok(())
    }
}

#[cfg(test)]
mod temp_path_tests {
    use super::temp_path_for;
    use std::path::Path;

    #[test]
    fn temp_path_is_sibling_with_pid_extension() {
        for (raw, pid) in [
            ("alloc.bin", 4242u32),
            ("state", 7),
            ("a.b.c", 99),
            (".hidden", 5),
        ] {
            let path = Path::new(raw);
            let tmp = temp_path_for(path, pid);
            assert_eq!(tmp.parent(), path.parent(), "{raw}");
            assert_eq!(tmp.file_stem(), path.file_stem(), "{raw}");
            assert_eq!(
                tmp.extension().map(|e| e.to_string_lossy()),
                Some(format!("tmp{pid}").into()),
                "{raw}"
            );
            assert_ne!(tmp, path, "{raw}");
        }
        let nested = Path::new("dir/sub/alloc.bin");
        let tmp = temp_path_for(nested, 4242);
        assert_eq!(tmp.parent(), nested.parent());
        assert_eq!(
            tmp.extension().map(|e| e.to_string_lossy()),
            Some("tmp4242".into())
        );
    }
}

#[cfg(test)]
mod state_codec_tests {
    use super::*;
    use crate::dbkey_layout;

    #[test]
    fn save_crash_points_never_expose_partial_content() {
        for step in 0..=3u8 {
            let visible = visible_after_crash(step);
            assert_eq!(visible & MIXED, 0, "step {step}");
            assert_ne!(visible & (OLD | NEW), 0, "step {step}");
        }
    }

    #[test]
    fn save_crash_model_rejects_an_unknown_step() {
        assert_eq!(visible_after_crash(4) & MIXED, MIXED);
    }

    #[test]
    fn dimension_header_roundtrip_holds_concretely() {
        for name in [&b""[..], b"counter", b"shard-counter"] {
            dimension_header_roundtrip::<128>(name, 3, 11, u128::MAX - 7, 0);
            dimension_header_roundtrip::<128>(name, 0, 0, 0, u32::MAX);
        }
    }

    #[test]
    fn lease_record_roundtrip_holds_concretely() {
        for node in [&b""[..], b"n1", b"node-42"] {
            lease_record_roundtrip::<128>(node, 7, 9, u128::MAX - 3, 1 << 100, 12345);
            lease_record_roundtrip::<128>(node, 0, 0, 0, 0, u64::MAX);
        }
    }

    fn sample_state() -> (
        AllocState,
        [u8; 16],
        std::collections::BTreeMap<String, u128>,
    ) {
        let layout = dbkey_layout();
        let maxima = counter_maxima(&layout).unwrap();
        let id = crate::registry::layout_id(&layout);
        let mut state = AllocState {
            dimensions: maxima
                .keys()
                .map(|k| (k.clone(), DimensionState::default()))
                .collect(),
        };
        let dim = state.dimensions.get_mut("counter").unwrap();
        dim.lease_seq = 7;
        dim.next_tick = 1_700_000_000_000;
        dim.next_counter = 12345;
        dim.leases.insert(
            "node-a".to_string(),
            Lease {
                epoch: 3,
                dimension: "counter".to_string(),
                node_id: "node-a".to_string(),
                tick: 1_700_000_000_000,
                start: 100,
                end_exclusive: 164,
                expires_at_ms: 1_700_000_060_000,
            },
        );
        dim.leases.insert(
            "node-b".to_string(),
            Lease {
                epoch: 1,
                dimension: "counter".to_string(),
                node_id: "node-b".to_string(),
                tick: 1_700_000_000_000,
                start: 164,
                end_exclusive: 228,
                expires_at_ms: 1_700_000_060_000,
            },
        );
        (state, id, maxima)
    }

    fn states_equal(a: &AllocState, b: &AllocState) -> bool {
        if a.dimensions.len() != b.dimensions.len() {
            return false;
        }
        a.dimensions.iter().all(|(name, dim)| {
            b.dimensions.get(name).is_some_and(|o| {
                dim.lease_seq == o.lease_seq
                    && dim.next_tick == o.next_tick
                    && dim.next_counter == o.next_counter
                    && dim.leases == o.leases
            })
        })
    }

    #[test]
    fn alloc_state_codec_roundtrips() {
        let (state, id, maxima) = sample_state();
        let encoded = encode_state(&id, &state);
        let decoded = decode_state(&encoded, &id, &maxima).unwrap();
        assert!(states_equal(&decoded, &state));
        let other_id = crate::registry::layout_id(&crate::multitenant_layout());
        assert!(decode_state(&encoded, &other_id, &maxima).is_err());
    }

    #[test]
    fn alloc_state_codec_rejects_every_truncation() {
        let (state, id, maxima) = sample_state();
        let encoded = encode_state(&id, &state);
        for cut in 0..encoded.len() {
            assert!(
                decode_state(&encoded[..cut], &id, &maxima).is_err(),
                "cut {cut}"
            );
        }
    }

    #[test]
    fn alloc_state_codec_rejects_every_single_byte_tamper() {
        let (state, id, maxima) = sample_state();
        let encoded = encode_state(&id, &state);
        for i in 0..encoded.len() {
            let mut tampered = encoded.clone();
            tampered[i] ^= 0xFF;
            if let Ok(decoded) = decode_state(&tampered, &id, &maxima) {
                assert!(!states_equal(&decoded, &state), "byte {i}");
            }
        }
    }

    fn temp_store(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("genoid-fs-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn filestore_save_load_overwrite_and_edges() {
        let dir = temp_store("roundtrip");
        let path = dir.join("nested").join("alloc.bin");
        let store = FileStore::new(path.clone());
        assert_eq!(store.load().unwrap(), None);
        store.save(b"first-state").unwrap();
        assert_eq!(store.load().unwrap(), Some(b"first-state".to_vec()));
        store.save(b"second-state-longer").unwrap();
        assert_eq!(store.load().unwrap(), Some(b"second-state-longer".to_vec()));
        let entries: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            entries.len(),
            1,
            "temp sibling must not remain: {entries:?}"
        );
        std::fs::write(&path, b"").unwrap();
        assert_eq!(store.load().unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn filestore_never_exposes_a_temp_file_after_a_crash() {
        let dir = temp_store("crash");
        let path = dir.join("alloc.bin");
        let store = FileStore::new(path.clone());
        store.save(b"old-state").unwrap();

        let tmp = temp_path_for(&path, std::process::id());
        std::fs::write(&tmp, b"new-state").unwrap();
        assert_eq!(
            store.load().unwrap(),
            Some(b"old-state".to_vec()),
            "a written but unrenamed temp must not be visible"
        );

        std::fs::write(&tmp, b"new").unwrap();
        assert_eq!(
            store.load().unwrap(),
            Some(b"old-state".to_vec()),
            "a partially written temp must not be visible"
        );

        std::fs::rename(&tmp, &path).unwrap();
        assert_eq!(
            store.load().unwrap(),
            Some(b"new".to_vec()),
            "after the rename the new content is what a reader sees"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
