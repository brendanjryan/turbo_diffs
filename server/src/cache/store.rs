//! Filesystem-backed content-addressable token cache.
//!
//! Files are stored as `{cache_dir}/{hex_key}.zstd`. An in-memory LRU index
//! tracks recently accessed keys to avoid redundant disk reads.

use crate::cache::types::{
    cache_key, deserialize_cached, key_to_hex, serialize_cached, CachedFile, CachedToken,
};
use crate::parse::{languages, tree_sitter as ts_parse};
use crate::wire::types::TokenType;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Token cache backed by the filesystem with an in-memory hot layer.
pub struct TokenCache {
    dir: PathBuf,
    hot: RwLock<HashMap<[u8; 32], Arc<CachedFile>>>,
    max_hot: usize,
}

impl TokenCache {
    /// Create a new cache rooted at `dir`. Creates the directory if needed.
    pub fn new(dir: impl Into<PathBuf>, max_hot: usize) -> Self {
        let dir = dir.into();
        std::fs::create_dir_all(&dir).ok();
        Self {
            dir,
            hot: RwLock::new(HashMap::new()),
            max_hot,
        }
    }

    /// Look up a cached file by content hash. Checks hot cache, then disk.
    pub fn get(&self, key: &[u8; 32]) -> Option<Arc<CachedFile>> {
        // Hot cache
        if let Some(entry) = self.hot.read().get(key) {
            return Some(Arc::clone(entry));
        }

        // Disk
        let path = self.key_path(key);
        let data = std::fs::read(&path).ok()?;
        let file = deserialize_cached(&data)?;
        let arc = Arc::new(file);

        // Promote to hot
        self.insert_hot(*key, Arc::clone(&arc));
        Some(arc)
    }

    /// Store a cached file. Writes to hot cache and disk.
    pub fn put(&self, key: [u8; 32], file: CachedFile) -> Arc<CachedFile> {
        let compressed = serialize_cached(&file);
        std::fs::write(self.key_path(&key), &compressed).ok();

        let arc = Arc::new(file);
        self.insert_hot(key, Arc::clone(&arc));
        arc
    }

    /// Parse a file and store the result. Returns the cached representation.
    pub fn parse_and_cache(&self, filename: &str, content: &str) -> Option<Arc<CachedFile>> {
        let (language, lang_id) = languages::language_for_extension(filename)?;
        let key = cache_key(lang_id, content);

        if let Some(cached) = self.get(&key) {
            return Some(cached);
        }

        let parsed = ts_parse::parse_source(content, language);
        let cached = parsed_to_cached(lang_id, &parsed);
        Some(self.put(key, cached))
    }

    /// Get from cache or parse on miss.
    pub fn get_or_parse(&self, filename: &str, content: &str) -> Option<Arc<CachedFile>> {
        let (_, lang_id) = languages::language_for_extension(filename)?;
        let key = cache_key(lang_id, content);

        if let Some(cached) = self.get(&key) {
            return Some(cached);
        }

        self.parse_and_cache(filename, content)
    }

    pub fn hot_count(&self) -> usize {
        self.hot.read().len()
    }

    pub fn clear(&self) {
        self.hot.write().clear();
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("zstd") {
                    std::fs::remove_file(entry.path()).ok();
                }
            }
        }
    }

    fn key_path(&self, key: &[u8; 32]) -> PathBuf {
        self.dir.join(format!("{}.zstd", key_to_hex(key)))
    }

    fn insert_hot(&self, key: [u8; 32], value: Arc<CachedFile>) {
        let mut hot = self.hot.write();
        if hot.len() >= self.max_hot {
            if let Some(&evict_key) = hot.keys().next() {
                hot.remove(&evict_key);
            }
        }
        hot.insert(key, value);
    }
}

/// Convert ParsedLines → CachedFile for storage.
fn parsed_to_cached(lang_id: u8, parsed: &[ts_parse::ParsedLine]) -> CachedFile {
    let mut line_texts = Vec::with_capacity(parsed.len());
    let mut line_tokens = Vec::with_capacity(parsed.len());

    for pl in parsed {
        line_texts.push(pl.text.clone());

        let mut tokens = Vec::with_capacity(pl.tokens.len());
        let mut offset: u16 = 0;
        for tok in &pl.tokens {
            let len = tok.text.len() as u16;
            tokens.push(CachedToken {
                token_type: tok.token_type as u8,
                col_start: offset,
                col_end: offset + len,
            });
            offset += len;
        }
        line_tokens.push(tokens);
    }

    CachedFile {
        lang_id,
        line_texts,
        line_tokens,
    }
}

/// Convert a CachedFile back to ParsedLines for the diff pipeline.
/// Only materializes tokens for lines where `needed[i]` is true.
pub fn cached_to_parsed_lines(
    cached: &CachedFile,
    needed: Option<&[bool]>,
) -> Vec<ts_parse::ParsedLine> {
    let mut result = Vec::with_capacity(cached.line_count());

    for (i, (text, tokens)) in cached
        .line_texts
        .iter()
        .zip(cached.line_tokens.iter())
        .enumerate()
    {
        let should_materialize = needed.is_none_or(|n| n.get(i).copied().unwrap_or(false));

        let spans = if !should_materialize || tokens.is_empty() {
            if text.is_empty() {
                Vec::new()
            } else {
                vec![ts_parse::TokenSpan {
                    token_type: TokenType::Plain,
                    text: text.clone(),
                }]
            }
        } else {
            let mut spans = Vec::with_capacity(tokens.len());
            for tok in tokens {
                let cs = tok.col_start as usize;
                let ce = (tok.col_end as usize).min(text.len());
                if ce > cs {
                    spans.push(ts_parse::TokenSpan {
                        token_type: tok.token_type(),
                        text: text[cs..ce].to_string(),
                    });
                }
            }
            spans
        };

        result.push(ts_parse::ParsedLine {
            text: text.clone(),
            tokens: spans,
        });
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_cache() -> TokenCache {
        let dir = std::env::temp_dir().join(format!("turbo_diffs_test_{}", std::process::id()));
        TokenCache::new(dir, 100)
    }

    #[test]
    fn parse_and_cache_roundtrip() {
        let cache = temp_cache();
        let content = "const x = 1;\nlet y = 2;";

        let result = cache.parse_and_cache("test.ts", content);
        assert!(result.is_some());
        let cached = result.unwrap();
        assert_eq!(cached.line_count(), 2);
        assert_eq!(cached.line_texts[0], "const x = 1;");

        // Second call hits cache
        let result2 = cache.get_or_parse("test.ts", content);
        assert!(result2.is_some());
        assert_eq!(cache.hot_count(), 1);

        cache.clear();
    }

    #[test]
    fn cached_to_parsed_full() {
        let cache = temp_cache();
        let content = "const x = 1;\nlet y = 2;";
        let cached = cache.parse_and_cache("test.ts", content).unwrap();
        let lines = cached_to_parsed_lines(&cached, None);

        assert_eq!(lines.len(), 2);
        for line in &lines {
            let concat: String = line.tokens.iter().map(|t| t.text.as_str()).collect();
            assert_eq!(concat, line.text);
        }
        cache.clear();
    }

    #[test]
    fn cached_to_parsed_selective() {
        let cache = temp_cache();
        let content = "const x = 1;\nlet y = 2;\nreturn z;";
        let cached = cache.parse_and_cache("test.ts", content).unwrap();

        let needed = vec![false, true, false];
        let lines = cached_to_parsed_lines(&cached, Some(&needed));

        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].tokens.len(), 1);
        assert_eq!(lines[0].tokens[0].token_type, TokenType::Plain);
        assert!(lines[1].tokens.len() > 1);
        cache.clear();
    }

    #[test]
    fn disk_persistence() {
        let dir = std::env::temp_dir().join(format!("turbo_diffs_disk_{}", std::process::id()));
        let content = "export function hello(): string { return 'hi'; }";

        {
            let cache = TokenCache::new(&dir, 100);
            cache.parse_and_cache("test.ts", content).unwrap();
        }

        // New instance should find it on disk
        {
            let cache = TokenCache::new(&dir, 100);
            assert_eq!(cache.hot_count(), 0);
            let result = cache.get_or_parse("test.ts", content);
            assert!(result.is_some());
        }

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unsupported_extension() {
        let cache = temp_cache();
        assert!(cache.parse_and_cache("test.xyz", "whatever").is_none());
        cache.clear();
    }
}
