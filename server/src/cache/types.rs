//! Cached parsed file — the minimal data needed for diffing and serialization.
//!
//! A CachedFile stores per-line token data (type + byte offsets) so that
//! tree-sitter parsing can be skipped entirely on cache hit. The cache key
//! is `sha256(lang_id || file_content)` — content-addressable.

use crate::wire::types::TokenType;
use serde::{Deserialize, Serialize};

/// A single token within a cached line: type + column byte range.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CachedToken {
    pub token_type: u8,
    pub col_start: u16,
    pub col_end: u16,
}

/// Pre-parsed file ready for diffing. Stores line texts + per-line tokens.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedFile {
    /// Language ID (matches wire format lang_id)
    pub lang_id: u8,
    /// Per-line text content (without trailing newline)
    pub line_texts: Vec<String>,
    /// Per-line token arrays. Each inner vec contains offset-based tokens.
    /// Parallel with `line_texts` — same length.
    pub line_tokens: Vec<Vec<CachedToken>>,
}

impl CachedFile {
    /// Number of lines in the cached file.
    pub fn line_count(&self) -> usize {
        self.line_texts.len()
    }
}

/// Compute the cache key for a file: sha256(lang_id || content).
pub fn cache_key(lang_id: u8, content: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update([lang_id]);
    hasher.update(content.as_bytes());
    hasher.finalize().into()
}

/// Hex-encode a cache key for filesystem storage.
pub fn key_to_hex(key: &[u8; 32]) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}

/// Serialize a CachedFile to bytes with zstd compression.
pub fn serialize_cached(file: &CachedFile) -> Vec<u8> {
    let raw = bincode::serialize(file).expect("bincode serialize failed");
    zstd::encode_all(raw.as_slice(), 3).expect("zstd compress failed")
}

/// Deserialize a CachedFile from zstd-compressed bytes.
pub fn deserialize_cached(data: &[u8]) -> Option<CachedFile> {
    let raw = zstd::decode_all(data).ok()?;
    bincode::deserialize(&raw).ok()
}

impl CachedToken {
    pub fn token_type(&self) -> TokenType {
        TokenType::from_nibble(self.token_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_is_deterministic() {
        let k1 = cache_key(0, "const x = 1;");
        let k2 = cache_key(0, "const x = 1;");
        assert_eq!(k1, k2);
    }

    #[test]
    fn cache_key_differs_by_content() {
        let k1 = cache_key(0, "const x = 1;");
        let k2 = cache_key(0, "const x = 2;");
        assert_ne!(k1, k2);
    }

    #[test]
    fn cache_key_differs_by_lang() {
        let k1 = cache_key(0, "const x = 1;");
        let k2 = cache_key(1, "const x = 1;");
        assert_ne!(k1, k2);
    }

    #[test]
    fn roundtrip_serialize_deserialize() {
        let file = CachedFile {
            lang_id: 0,
            line_texts: vec!["const x = 1;".to_string(), "let y = 2;".to_string()],
            line_tokens: vec![
                vec![
                    CachedToken { token_type: 1, col_start: 0, col_end: 5 },
                    CachedToken { token_type: 9, col_start: 6, col_end: 7 },
                ],
                vec![
                    CachedToken { token_type: 1, col_start: 0, col_end: 3 },
                ],
            ],
        };
        let compressed = serialize_cached(&file);
        let restored = deserialize_cached(&compressed).unwrap();
        assert_eq!(restored.lang_id, file.lang_id);
        assert_eq!(restored.line_texts, file.line_texts);
        assert_eq!(restored.line_tokens.len(), file.line_tokens.len());
        assert_eq!(restored.line_tokens[0].len(), 2);
        assert_eq!(restored.line_tokens[0][0].token_type, 1);
    }

    #[test]
    fn key_to_hex_is_64_chars() {
        let k = cache_key(0, "test");
        let hex = key_to_hex(&k);
        assert_eq!(hex.len(), 64);
    }
}
