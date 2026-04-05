//! Data structures for diff hunks and diff lines.
//!
//! A hunk is a contiguous region of changes in the diff. Each hunk contains
//! a mix of context, deletion, and addition lines.

use crate::parse::tree_sitter::ParsedLine;

/// Which side of the diff a line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSide {
    /// Unchanged context line (present in both old and new)
    Context = 0,
    /// Deleted line (only in old)
    Deletion = 1,
    /// Added line (only in new)
    Addition = 2,
}

/// A character-level change range within a line.
/// Byte offsets [start, end) into the line's text.
#[derive(Debug, Clone)]
pub struct InlineRange {
    pub start: u16,
    pub end: u16,
}

/// A single line in the diff output.
#[derive(Debug, Clone)]
pub struct DiffLine {
    /// Whether this is context, deletion, or addition
    pub side: LineSide,
    /// The line number (0-based) in the old file for context/deletion,
    /// or in the new file for additions
    pub line_number: u16,
    /// For context lines only: 0-based line index in the **new** file (for split-view gutters).
    pub companion_line_number: Option<u16>,
    /// The parsed tokens for this line
    pub parsed: ParsedLine,
    /// Character-level inline change ranges (empty if no inline diff)
    pub inline_ranges: Vec<InlineRange>,
}

/// A contiguous hunk of changes.
#[derive(Debug, Clone)]
pub struct Hunk {
    /// 0-based start line in the old file
    pub del_start: u16,
    /// Number of deleted lines
    pub del_count: u16,
    /// 0-based start line in the new file
    pub add_start: u16,
    /// Number of added lines
    pub add_count: u16,
    /// The lines in this hunk (context + deletions + additions)
    pub lines: Vec<DiffLine>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::tree_sitter::{ParsedLine, TokenSpan};
    use crate::wire::types::TokenType;

    #[test]
    fn line_side_values() {
        assert_eq!(LineSide::Context as u8, 0);
        assert_eq!(LineSide::Deletion as u8, 1);
        assert_eq!(LineSide::Addition as u8, 2);
    }

    #[test]
    fn line_side_equality() {
        assert_eq!(LineSide::Context, LineSide::Context);
        assert_ne!(LineSide::Context, LineSide::Deletion);
        assert_ne!(LineSide::Deletion, LineSide::Addition);
    }

    #[test]
    fn inline_range_fields() {
        let r = InlineRange { start: 5, end: 10 };
        assert_eq!(r.start, 5);
        assert_eq!(r.end, 10);
    }

    #[test]
    fn diff_line_construction() {
        let line = DiffLine {
            side: LineSide::Deletion,
            line_number: 42,
            companion_line_number: None,
            parsed: ParsedLine {
                text: "hello".to_string(),
                tokens: vec![TokenSpan {
                    token_type: TokenType::Plain,
                    text: "hello".to_string(),
                }],
            },
            inline_ranges: vec![InlineRange { start: 0, end: 5 }],
        };
        assert_eq!(line.side, LineSide::Deletion);
        assert_eq!(line.line_number, 42);
        assert!(line.companion_line_number.is_none());
        assert_eq!(line.inline_ranges.len(), 1);
    }

    #[test]
    fn hunk_construction() {
        let hunk = Hunk {
            del_start: 10,
            del_count: 3,
            add_start: 12,
            add_count: 5,
            lines: vec![],
        };
        assert_eq!(hunk.del_start, 10);
        assert_eq!(hunk.del_count, 3);
        assert_eq!(hunk.add_start, 12);
        assert_eq!(hunk.add_count, 5);
        assert!(hunk.lines.is_empty());
    }

    #[test]
    fn context_line_with_companion() {
        let line = DiffLine {
            side: LineSide::Context,
            line_number: 5,
            companion_line_number: Some(7),
            parsed: ParsedLine {
                text: "ctx".to_string(),
                tokens: vec![],
            },
            inline_ranges: vec![],
        };
        assert_eq!(line.companion_line_number, Some(7));
    }
}
