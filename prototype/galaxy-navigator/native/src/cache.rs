// cache.rs — byte-budgeted in-memory LRU and bounded atomic disk tile cache.
use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::Hash;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug)]
struct MemoryEntry {
    bytes: Arc<[u8]>,
    touched: u64,
}

#[derive(Debug)]
pub struct MemoryTileCache<K> {
    entries: HashMap<K, MemoryEntry>,
    current_bytes: usize,
    maximum_bytes: usize,
    clock: u64,
}

impl<K: Eq + Hash + Clone> MemoryTileCache<K> {
    pub fn new(maximum_bytes: usize) -> Self {
        Self { entries: HashMap::new(), current_bytes: 0, maximum_bytes, clock: 0 }
    }

    pub fn get(&mut self, key: &K) -> Option<Arc<[u8]>> {
        self.clock = self.clock.wrapping_add(1);
        let entry = self.entries.get_mut(key)?;
        entry.touched = self.clock;
        Some(Arc::clone(&entry.bytes))
    }

    pub fn insert(&mut self, key: K, bytes: Arc<[u8]>) -> bool {
        if bytes.len() > self.maximum_bytes { return false; }
        if let Some(previous) = self.entries.remove(&key) {
            self.current_bytes -= previous.bytes.len();
        }
        while self.current_bytes.saturating_add(bytes.len()) > self.maximum_bytes {
            let Some(oldest) = self.entries.iter().min_by_key(|(_, entry)| entry.touched).map(|(key, _)| key.clone()) else {
                return false;
            };
            if let Some(evicted) = self.entries.remove(&oldest) {
                self.current_bytes -= evicted.bytes.len();
            }
        }
        self.clock = self.clock.wrapping_add(1);
        self.current_bytes += bytes.len();
        self.entries.insert(key, MemoryEntry { bytes, touched: self.clock });
        true
    }

    pub fn current_bytes(&self) -> usize { self.current_bytes }
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
    pub fn maximum_bytes(&self) -> usize { self.maximum_bytes }
}

#[derive(Debug, Clone)]
pub struct DiskTileCache {
    root: PathBuf,
    maximum_bytes: u64,
    maximum_tile_bytes: u64,
}

impl DiskTileCache {
    pub fn new(root: impl Into<PathBuf>, maximum_bytes: u64, maximum_tile_bytes: u64) -> Self {
        Self { root: root.into(), maximum_bytes, maximum_tile_bytes }
    }

    pub fn read(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        let path = self.path_for(key);
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if metadata.len() > self.maximum_tile_bytes {
            let _ = fs::remove_file(path);
            return Ok(None);
        }
        let file = File::open(path)?;
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take(self.maximum_tile_bytes.saturating_add(1)).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > self.maximum_tile_bytes {
            return Ok(None);
        }
        Ok(Some(bytes))
    }

    pub fn write_atomic(&self, key: &str, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() as u64 > self.maximum_tile_bytes || bytes.len() as u64 > self.maximum_bytes {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "tile exceeds disk cache budget"));
        }
        fs::create_dir_all(&self.root)?;
        let destination = self.path_for(key);
        let temp = self.root.join(format!(".tile-{}-{}.tmp", std::process::id(), TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)));
        {
            let mut file = File::create(&temp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        fs::rename(&temp, &destination)?;
        self.enforce_budget(&destination)?;
        Ok(())
    }

    fn enforce_budget(&self, keep: &Path) -> io::Result<()> {
        let mut files = Vec::new();
        let mut total = 0_u64;
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() { continue; }
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "tmp") { continue; }
            let metadata = entry.metadata()?;
            total = total.saturating_add(metadata.len());
            let modified = metadata.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            files.push((modified, path, metadata.len()));
        }
        files.sort_by_key(|(modified, _, _)| *modified);
        for (_, path, size) in files {
            if total <= self.maximum_bytes { break; }
            if path == keep { continue; }
            fs::remove_file(path)?;
            total = total.saturating_sub(size);
        }
        if total > self.maximum_bytes {
            return Err(io::Error::other("disk cache budget cannot be satisfied"));
        }
        Ok(())
    }

    fn path_for(&self, key: &str) -> PathBuf {
        let digest = Sha256::digest(key.as_bytes());
        self.root.join(format!("{digest:x}.tile"))
    }
}

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("galactic-cache-test-{}-{nonce}", std::process::id()))
    }

    #[test]
    fn memory_cache_evicts_least_recently_used_data_to_stay_under_budget() {
        let mut cache = MemoryTileCache::new(6);
        assert!(cache.insert("a", Arc::from(&b"aaa"[..])));
        assert!(cache.insert("b", Arc::from(&b"bbb"[..])));
        assert!(cache.get(&"a").is_some());
        assert!(cache.insert("c", Arc::from(&b"ccc"[..])));
        assert!(cache.get(&"a").is_some());
        assert!(cache.get(&"b").is_none());
        assert_eq!(cache.current_bytes(), 6);
    }

    #[test]
    fn oversized_memory_entry_is_rejected_without_mutating_cache() {
        let mut cache = MemoryTileCache::<u8>::new(4);
        assert!(!cache.insert(1, Arc::from(&b"12345"[..])));
        assert_eq!(cache.current_bytes(), 0);
    }

    #[test]
    fn disk_cache_writes_reads_and_enforces_total_budget() {
        let root = temp_dir();
        let cache = DiskTileCache::new(&root, 6, 6);
        cache.write_atomic("a", b"1234").unwrap();
        assert_eq!(cache.read("a").unwrap().unwrap(), b"1234");
        cache.write_atomic("b", b"5678").unwrap();
        let remaining: u64 = fs::read_dir(&root).unwrap().filter_map(Result::ok)
            .filter_map(|entry| entry.metadata().ok()).map(|meta| meta.len()).sum();
        assert!(remaining <= 6);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn disk_cache_rejects_oversized_tile() {
        let root = temp_dir();
        let cache = DiskTileCache::new(&root, 8, 4);
        assert!(cache.write_atomic("huge", b"12345").is_err());
        assert!(!root.exists());
    }
}
