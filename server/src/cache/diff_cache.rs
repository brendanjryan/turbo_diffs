//! Full diff result cache — caches the entire binary wire-format response.
//!
//! Keyed by `sha256(filename + old_content + new_content)`. On cache hit,
//! all computation (parsing, diffing, serialization) is skipped entirely.

use parking_lot::RwLock;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;

/// In-memory cache of fully-serialized diff responses.
pub struct DiffResultCache {
    map: RwLock<HashMap<[u8; 32], Arc<Vec<u8>>>>,
    max_entries: usize,
}

impl DiffResultCache {
    /// Create a new cache with the given maximum number of entries.
    pub fn new(max_entries: usize) -> Self {
        Self {
            map: RwLock::new(HashMap::new()),
            max_entries,
        }
    }

    /// Compute a cache key from the diff inputs.
    pub fn cache_key(filename: &str, old_content: &str, new_content: &str) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(filename.as_bytes());
        hasher.update(b"\0");
        hasher.update(old_content.as_bytes());
        hasher.update(b"\0");
        hasher.update(new_content.as_bytes());
        hasher.finalize().into()
    }

    /// Look up a cached response by key.
    pub fn get(&self, key: &[u8; 32]) -> Option<Arc<Vec<u8>>> {
        self.map.read().get(key).cloned()
    }

    /// Store a response in the cache.
    pub fn put(&self, key: [u8; 32], data: Vec<u8>) -> Arc<Vec<u8>> {
        let arc = Arc::new(data);
        let mut map = self.map.write();
        if map.len() >= self.max_entries {
            // Evict an arbitrary entry (HashMap iteration order)
            if let Some(&evict_key) = map.keys().next() {
                map.remove(&evict_key);
            }
        }
        map.insert(key, Arc::clone(&arc));
        arc
    }

    /// Number of entries currently in the cache.
    pub fn len(&self) -> usize {
        self.map.read().len()
    }

    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.map.read().is_empty()
    }

    /// Clear all entries.
    pub fn clear(&self) {
        self.map.write().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_deterministic() {
        let k1 = DiffResultCache::cache_key("foo.ts", "old", "new");
        let k2 = DiffResultCache::cache_key("foo.ts", "old", "new");
        assert_eq!(k1, k2);
    }

    #[test]
    fn cache_key_differs_by_filename() {
        let k1 = DiffResultCache::cache_key("a.ts", "old", "new");
        let k2 = DiffResultCache::cache_key("b.ts", "old", "new");
        assert_ne!(k1, k2);
    }

    #[test]
    fn cache_key_differs_by_content() {
        let k1 = DiffResultCache::cache_key("a.ts", "old1", "new");
        let k2 = DiffResultCache::cache_key("a.ts", "old2", "new");
        assert_ne!(k1, k2);
    }

    #[test]
    fn cache_key_differs_by_new_content() {
        let k1 = DiffResultCache::cache_key("a.ts", "old", "new1");
        let k2 = DiffResultCache::cache_key("a.ts", "old", "new2");
        assert_ne!(k1, k2);
    }

    #[test]
    fn put_and_get() {
        let cache = DiffResultCache::new(100);
        let key = DiffResultCache::cache_key("f.ts", "a", "b");
        let data = vec![1, 2, 3, 4];
        cache.put(key, data.clone());

        let got = cache.get(&key).unwrap();
        assert_eq!(&*got, &data);
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn miss_returns_none() {
        let cache = DiffResultCache::new(100);
        let key = DiffResultCache::cache_key("f.ts", "a", "b");
        assert!(cache.get(&key).is_none());
    }

    #[test]
    fn eviction_at_capacity() {
        let cache = DiffResultCache::new(2);
        let k1 = DiffResultCache::cache_key("1.ts", "a", "b");
        let k2 = DiffResultCache::cache_key("2.ts", "a", "b");
        let k3 = DiffResultCache::cache_key("3.ts", "a", "b");

        cache.put(k1, vec![1]);
        cache.put(k2, vec![2]);
        assert_eq!(cache.len(), 2);

        cache.put(k3, vec![3]);
        // One entry was evicted, so still at max capacity
        assert_eq!(cache.len(), 2);
        // k3 should definitely be present
        assert!(cache.get(&k3).is_some());
    }

    #[test]
    fn clear_empties_cache() {
        let cache = DiffResultCache::new(100);
        let key = DiffResultCache::cache_key("f.ts", "a", "b");
        cache.put(key, vec![1, 2, 3]);
        assert!(!cache.is_empty());
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn different_inputs_produce_different_keys() {
        // Ensure different old/new content distributions produce different keys
        let k1 = DiffResultCache::cache_key("f.ts", "alpha", "beta");
        let k2 = DiffResultCache::cache_key("f.ts", "alphabeta", "");
        assert_ne!(k1, k2);
    }
}
