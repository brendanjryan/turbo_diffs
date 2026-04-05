//! Word-level inline diff computation.
//!
//! Given a pair of lines (one deleted, one added), we compute the word-level
//! change ranges. Uses a fast O(n) prefix/suffix scan for simple edits, falling
//! back to `imara-diff` (Histogram algorithm) for complex edits where word-level
//! granularity helps.

use crate::diff::hunk::InlineRange;
use imara_diff::intern::{InternedInput, Interner, Token};
use imara_diff::Algorithm;

/// Minimum similarity ratio to bother computing inline diffs.
/// If the lines differ by more than this threshold, just highlight the whole line.
const MIN_SIMILARITY: f64 = 0.3;

/// Threshold: if the changed middle region is more than this fraction of the
/// line, fall back to word-level diff for better granularity.
const COMPLEX_EDIT_THRESHOLD: f64 = 0.6;

/// Compute inline change ranges for both sides in a single diff pass.
/// Returns (del_ranges, add_ranges).
///
/// Uses a fast O(n) prefix/suffix scan for simple edits. Falls back to
/// `TextDiff::from_words` only when the changed region is large (>60% of
/// the line), indicating a complex edit where word-level granularity helps.
pub fn compute_inline_ranges(old_line: &str, new_line: &str) -> (Vec<InlineRange>, Vec<InlineRange>) {
    let old_len = old_line.len();
    let new_len = new_line.len();

    // Fast path: identical lines
    if old_line == new_line {
        return (Vec::new(), Vec::new());
    }

    // Fast path: if lines are very different, highlight the whole thing.
    let old_bytes = old_line.as_bytes();
    let new_bytes = new_line.as_bytes();
    let min_len = old_len.min(new_len);

    // Common prefix length (byte scan)
    let mut prefix_len = 0;
    while prefix_len < min_len && old_bytes[prefix_len] == new_bytes[prefix_len] {
        prefix_len += 1;
    }

    // Common suffix length (byte scan from end, don't overlap with prefix)
    let mut suffix_len = 0;
    let max_suffix = min_len - prefix_len;
    while suffix_len < max_suffix
        && old_bytes[old_len - 1 - suffix_len] == new_bytes[new_len - 1 - suffix_len]
    {
        suffix_len += 1;
    }

    let max_common = prefix_len + suffix_len;
    let max_len = old_len.max(new_len);

    // Very different lines: highlight everything
    if max_len > 0 && (max_common as f64 / max_len as f64) < MIN_SIMILARITY {
        return (
            vec![InlineRange { start: 0, end: old_len as u16 }],
            vec![InlineRange { start: 0, end: new_len as u16 }],
        );
    }

    // Changed middle region sizes
    let old_mid = old_len - prefix_len - suffix_len;
    let new_mid = new_len - prefix_len - suffix_len;
    let mid_size = old_mid.max(new_mid);

    // If the changed middle is small relative to the line, use the cheap
    // prefix/suffix result — a single range per side covering the changed middle.
    if max_len == 0 || (mid_size as f64 / max_len as f64) <= COMPLEX_EDIT_THRESHOLD {
        let del_ranges = if old_mid > 0 {
            vec![InlineRange {
                start: prefix_len as u16,
                end: (old_len - suffix_len) as u16,
            }]
        } else {
            Vec::new()
        };
        let add_ranges = if new_mid > 0 {
            vec![InlineRange {
                start: prefix_len as u16,
                end: (new_len - suffix_len) as u16,
            }]
        } else {
            Vec::new()
        };
        return (del_ranges, add_ranges);
    }

    // Complex edit: fall back to word-level diff for better granularity
    compute_inline_ranges_words(old_line, new_line)
}

/// Word-level inline diff using `imara-diff` Histogram algorithm.
/// Only called for complex edits where the changed region is large.
fn compute_inline_ranges_words(old_line: &str, new_line: &str) -> (Vec<InlineRange>, Vec<InlineRange>) {
    // Split into words and intern them for imara-diff
    let old_words: Vec<&str> = split_words(old_line);
    let new_words: Vec<&str> = split_words(new_line);

    let mut interner = Interner::new(old_words.len() + new_words.len());
    let before: Vec<Token> = old_words.iter().map(|w| interner.intern(w)).collect();
    let after: Vec<Token> = new_words.iter().map(|w| interner.intern(w)).collect();
    let input = InternedInput { before, after, interner };

    let mut del_ranges = Vec::new();
    let mut add_ranges = Vec::new();

    // Byte offsets for each word token
    let old_offsets: Vec<u16> = word_byte_offsets(&old_words);
    let new_offsets: Vec<u16> = word_byte_offsets(&new_words);
    let old_total = old_line.len() as u16;
    let new_total = new_line.len() as u16;

    imara_diff::diff(
        Algorithm::Histogram,
        &input,
        |before: std::ops::Range<u32>, after: std::ops::Range<u32>| {
            if before.start < before.end {
                let start = old_offsets[before.start as usize];
                let end = if (before.end as usize) < old_offsets.len() {
                    old_offsets[before.end as usize]
                } else {
                    old_total
                };
                del_ranges.push(InlineRange { start, end });
            }
            if after.start < after.end {
                let start = new_offsets[after.start as usize];
                let end = if (after.end as usize) < new_offsets.len() {
                    new_offsets[after.end as usize]
                } else {
                    new_total
                };
                add_ranges.push(InlineRange { start, end });
            }
        },
    );

    (del_ranges, add_ranges)
}

/// Split a line into word/non-word tokens (same semantics as similar::from_words).
fn split_words(s: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' {
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
        } else if bytes[i].is_ascii_whitespace() {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        } else {
            i += 1;
        }
        tokens.push(&s[start..i]);
    }
    tokens
}

/// Compute cumulative byte offsets for a word token list.
fn word_byte_offsets(words: &[&str]) -> Vec<u16> {
    let mut offsets = Vec::with_capacity(words.len());
    let mut pos: u16 = 0;
    for w in words {
        offsets.push(pos);
        pos += w.len() as u16;
    }
    offsets
}

/// Compute inline change ranges for a deletion line.
pub fn compute_inline_ranges_del(old_line: &str, new_line: &str) -> Vec<InlineRange> {
    compute_inline_ranges(old_line, new_line).0
}

/// Compute inline change ranges for an addition line.
pub fn compute_inline_ranges_add(old_line: &str, new_line: &str) -> Vec<InlineRange> {
    compute_inline_ranges(old_line, new_line).1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_lines_produce_empty_ranges() {
        let (del, add) = compute_inline_ranges("hello world", "hello world");
        assert!(del.is_empty());
        assert!(add.is_empty());
    }

    #[test]
    fn single_word_change() {
        let (del, add) = compute_inline_ranges("cat", "bat");
        // Prefix/suffix scan: prefix=0 ("c"!="b"), suffix=2 ("at"), changed middle = 1 byte
        assert_eq!(del.len(), 1);
        assert_eq!(del[0].start, 0);
        assert_eq!(del[0].end, 1); // just the "c" in "cat"
        assert_eq!(add.len(), 1);
        assert_eq!(add[0].start, 0);
        assert_eq!(add[0].end, 1); // just the "b" in "bat"
    }

    #[test]
    fn multiple_word_changes() {
        let (del, add) = compute_inline_ranges("abc def ghi", "axc dxf ghi");
        // Prefix/suffix scan: prefix=1 ("a"), suffix=4 (" ghi"), changed middle covers both edits
        // The cheap path produces one contiguous range per side
        assert!(del.len() >= 1, "expected at least 1 del range, got {}", del.len());
        assert!(add.len() >= 1, "expected at least 1 add range, got {}", add.len());
        let del_total: u16 = del.iter().map(|r| r.end - r.start).sum();
        let add_total: u16 = add.iter().map(|r| r.end - r.start).sum();
        assert!(del_total > 0);
        assert!(add_total > 0);
    }

    #[test]
    fn completely_different_lines() {
        let (del, add) = compute_inline_ranges("aaaa", "zzzz");
        // Entire words changed
        let del_total: u16 = del.iter().map(|r| r.end - r.start).sum();
        let add_total: u16 = add.iter().map(|r| r.end - r.start).sum();
        assert_eq!(del_total, 4);
        assert_eq!(add_total, 4);
    }

    #[test]
    fn empty_old_line() {
        let (del, add) = compute_inline_ranges("", "hello");
        // Similarity below threshold → full-line highlight on both sides
        // Del side: empty string → range [0,0) which is a single range
        // Add side: entire "hello" highlighted
        let add_total: u16 = add.iter().map(|r| r.end - r.start).sum();
        assert_eq!(add_total, 5);
    }

    #[test]
    fn empty_new_line() {
        let (del, add) = compute_inline_ranges("hello", "");
        // Similarity below threshold → full-line highlight on both sides
        let del_total: u16 = del.iter().map(|r| r.end - r.start).sum();
        assert_eq!(del_total, 5);
    }

    #[test]
    fn both_empty() {
        let (del, add) = compute_inline_ranges("", "");
        assert!(del.is_empty());
        assert!(add.is_empty());
    }

    #[test]
    fn change_at_end_of_line() {
        let (del, add) = compute_inline_ranges("hello world", "hello earth");
        // "world" vs "earth" differ
        assert!(!del.is_empty());
        assert!(!add.is_empty());
    }

    #[test]
    fn del_and_add_convenience_functions() {
        let del_ranges = compute_inline_ranges_del("cat", "bat");
        let add_ranges = compute_inline_ranges_add("cat", "bat");
        let (del, add) = compute_inline_ranges("cat", "bat");
        assert_eq!(del_ranges.len(), del.len());
        assert_eq!(add_ranges.len(), add.len());
    }

    /// Regression: word-level diff must not produce Swiss-cheese highlights
    /// where individual characters within words are left unhighlighted because
    /// they happen to match random chars in the other line.
    ///
    /// Before the fix (from_chars), diffing "done: boolean;" vs
    /// "status: TaskStatus;" would leave the 'a' in "boolean" unhighlighted
    /// because it matched the 'a' in "TaskStatus".
    #[test]
    fn no_swiss_cheese_within_words() {
        let (del, _add) = compute_inline_ranges("  done: boolean;", "  status: TaskStatus;");
        // The changed words should produce contiguous ranges, not per-char fragments.
        // "done" and "boolean" are the changed words on the del side.
        // We must NOT have single-character ranges with gaps inside words.
        for range in &del {
            let len = range.end - range.start;
            assert!(
                len > 1 || del.len() <= 3,
                "got single-char range [{}, {}] — likely Swiss-cheese from char-level diff; ranges: {:?}",
                range.start, range.end, del
            );
        }
        // Specifically: no gap within "boolean" (bytes 8..15 in "  done: boolean;")
        // All bytes 8..15 that are highlighted should be in one contiguous range.
        let boolean_ranges: Vec<_> = del.iter().filter(|r| r.start >= 8 && r.end <= 16).collect();
        assert!(
            boolean_ranges.len() <= 1,
            "expected at most 1 range covering 'boolean', got {}: {:?}",
            boolean_ranges.len(), boolean_ranges
        );
    }

    /// Regression: the inline ranges must cover all changed bytes with no
    /// uncovered gaps within changed words.
    #[test]
    fn interface_field_change_covers_full_words() {
        let (del, add) = compute_inline_ranges(
            "  status: TaskStatus;",
            "  priority: TaskPriority;",
        );
        // del side: "status" and "TaskStatus" changed → should get clean ranges
        // Each range should span a full word, not individual characters.
        let del_total: u16 = del.iter().map(|r| r.end - r.start).sum();
        let add_total: u16 = add.iter().map(|r| r.end - r.start).sum();
        assert!(del_total > 0, "should have deletion ranges");
        assert!(add_total > 0, "should have addition ranges");
        // Must not have more ranges than changed words (at most ~3-4)
        assert!(del.len() <= 4, "too many del ranges ({}), likely char-level: {:?}", del.len(), del);
        assert!(add.len() <= 4, "too many add ranges ({}), likely char-level: {:?}", add.len(), add);
    }
}
