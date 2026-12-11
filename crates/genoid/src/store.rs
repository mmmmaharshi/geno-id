//! Durable byte stores for allocator state and counter allocation errors.

use std::fmt;
#[cfg(unix)]
use std::fs::File;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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
        let existed = self.path.exists();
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
            Ok(()) if !existed => sync_parent_dir(&self.path),
            Ok(()) => Ok(()),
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

#[cfg(test)]
mod store_tests {
    use super::*;

    #[test]
    fn repeated_saves_replace_contents_and_leave_no_temp() {
        let dir = std::env::temp_dir().join(format!("genoid-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("state.bin");
        let store = FileStore::new(&path);
        store.save(b"first").unwrap();
        store.save(b"second").unwrap();
        assert_eq!(store.load().unwrap().as_deref(), Some(&b"second"[..]));
        let mut names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["state.bin".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }
}
