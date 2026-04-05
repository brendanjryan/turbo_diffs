//! Wire format types — the binary protocol spoken between the Rust server and the
//! TypeScript client.
//!
//! # Wire Format Overview
//!
//! Every message starts with a 1-byte tag, followed by a fixed-size or
//! length-prefixed body. All multi-byte integers are **little-endian**.
//!
//! ## Message Tags
//!
//! | Tag  | Name   | Description                                       |
//! |------|--------|---------------------------------------------------|
//! | 0x01 | Header | File metadata (language, line counts)              |
//! | 0x02 | Hunk   | Hunk boundaries (del/add start + count)            |
//! | 0x03 | Line   | A single diff line with tokens and inline ranges   |
//! | 0x04 | Done   | End-of-stream with timing information               |
//!
//! ## TAG 0x01 — Header (10 + N bytes after tag)
//!
//! ```text
//! [1] tag = 0x01
//! [1] lang_id          — u8, language identifier (0 = TypeScript)
//! [2] old_line_count   — u16 LE, number of lines in the old file
//! [2] new_line_count   — u16 LE, number of lines in the new file
//! [4] theme_css_len    — u32 LE, UTF-8 byte length of theme CSS (may be 0)
//! [N] theme_css        — UTF-8 fragment for Shadow `unsafeCSS` (variables + .td-* rules)
//! ```
//!
//! ## TAG 0x02 — Hunk (9 bytes total)
//!
//! ```text
//! [1] tag = 0x02
//! [2] del_start   — u16 LE, 0-based line index in old file
//! [2] del_count   — u16 LE, number of deleted lines
//! [2] add_start   — u16 LE, 0-based line index in new file
//! [2] add_count   — u16 LE, number of added lines
//! ```
//!
//! ## TAG 0x03 — Line (variable length)
//!
//! ```text
//! [1] tag = 0x03
//! [1] side_flags:
//!       bits 0-1 = side (0=context, 1=deletion, 2=addition)
//!       bit 2    = has_inline_change (1 if inline ranges follow tokens)
//! [2] line_number   — u16 LE, 0-based line in old file (ctx/del) or new file (add)
//! [2] companion_line_number — u16 LE, 0-based line in new file for context; 0xFFFF if unused
//! [2] token_count   — u16 LE, number of tokens following
//!
//! For each token:
//!   [1] packed byte:
//!       high nibble (bits 4-7) = token_type (see TokenType enum)
//!       low nibble  (bits 0-3) = length_mode
//!         If low nibble < 15: token text length = low nibble (1..14 chars)
//!         If low nibble == 15: next 2 bytes are u16 LE text length
//!   [0 or 2] optional u16 LE length (only if low nibble was 15)
//!
//! If has_inline_change bit is set:
//!   [1] range_count — u8, number of inline change ranges
//!   For each range:
//!     [2] start_offset — u16 LE, byte offset into line text
//!     [2] end_offset   — u16 LE, byte offset into line text
//! ```
//!
//! ## TAG 0x04 — Done (13 bytes total)
//!
//! ```text
//! [1] tag = 0x04
//! [4] parse_us  — u32 LE, microseconds spent parsing
//! [4] diff_us   — u32 LE, microseconds spent diffing
//! [4] total_us  — u32 LE, total microseconds
//! ```
//!
//! ## Token Type Vocabulary (4-bit, high nibble)
//!
//! | Value | Meaning      |
//! |-------|-------------|
//! | 0x0   | plain text  |
//! | 0x1   | keyword     |
//! | 0x2   | string      |
//! | 0x3   | comment     |
//! | 0x4   | function    |
//! | 0x5   | type        |
//! | 0x6   | number      |
//! | 0x7   | operator    |
//! | 0x8   | punctuation |
//! | 0x9   | variable    |
//! | 0xA-F | reserved    |

/// Tag bytes for each message type in the wire protocol.
pub const TAG_HEADER: u8 = 0x01;
pub const TAG_HUNK: u8 = 0x02;
pub const TAG_LINE: u8 = 0x03;
pub const TAG_DONE: u8 = 0x04;

/// Semantic token type — fits in a 4-bit nibble (high nibble of the packed token byte).
///
/// These values are part of the wire protocol and must remain stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TokenType {
    /// 0x0 — Plain text (no specific semantic meaning)
    Plain = 0x0,
    /// 0x1 — Language keyword (if, else, return, function, etc.)
    Keyword = 0x1,
    /// 0x2 — String literal or template string
    String = 0x2,
    /// 0x3 — Comment (line or block)
    Comment = 0x3,
    /// 0x4 — Function name (declaration or call)
    Function = 0x4,
    /// 0x5 — Type name or type annotation
    Type = 0x5,
    /// 0x6 — Numeric literal
    Number = 0x6,
    /// 0x7 — Operator (+, -, =, ==, etc.)
    Operator = 0x7,
    /// 0x8 — Punctuation ( (, ), {, }, etc.)
    Punctuation = 0x8,
    /// 0x9 — Variable or property name
    Variable = 0x9,
}

impl TokenType {
    /// Convert from the raw nibble value. Returns Plain for unknown values.
    pub fn from_nibble(val: u8) -> Self {
        match val {
            0x0 => Self::Plain,
            0x1 => Self::Keyword,
            0x2 => Self::String,
            0x3 => Self::Comment,
            0x4 => Self::Function,
            0x5 => Self::Type,
            0x6 => Self::Number,
            0x7 => Self::Operator,
            0x8 => Self::Punctuation,
            0x9 => Self::Variable,
            _ => Self::Plain,
        }
    }

    /// Short label for debug output (e.g. "kw", "fn", "str")
    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Plain => "_",
            Self::Keyword => "kw",
            Self::String => "str",
            Self::Comment => "cmt",
            Self::Function => "fn",
            Self::Type => "ty",
            Self::Number => "num",
            Self::Operator => "op",
            Self::Punctuation => "p",
            Self::Variable => "var",
        }
    }

    /// Human-readable name for debug output
    pub fn name(&self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Keyword => "keyword",
            Self::String => "string",
            Self::Comment => "comment",
            Self::Function => "function",
            Self::Type => "type",
            Self::Number => "number",
            Self::Operator => "operator",
            Self::Punctuation => "punctuation",
            Self::Variable => "variable",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_constants_have_correct_values() {
        assert_eq!(TAG_HEADER, 0x01);
        assert_eq!(TAG_HUNK, 0x02);
        assert_eq!(TAG_LINE, 0x03);
        assert_eq!(TAG_DONE, 0x04);
    }

    #[test]
    fn token_type_values_fit_in_4_bits() {
        let all = [
            TokenType::Plain,
            TokenType::Keyword,
            TokenType::String,
            TokenType::Comment,
            TokenType::Function,
            TokenType::Type,
            TokenType::Number,
            TokenType::Operator,
            TokenType::Punctuation,
            TokenType::Variable,
        ];
        for tt in &all {
            assert!((*tt as u8) <= 0x0F, "{:?} = {} exceeds 4-bit range", tt, *tt as u8);
        }
    }

    #[test]
    fn token_type_from_nibble_roundtrips() {
        for val in 0u8..=9 {
            let tt = TokenType::from_nibble(val);
            assert_eq!(tt as u8, val);
        }
    }

    #[test]
    fn token_type_from_nibble_unknown_returns_plain() {
        for val in 10u8..=15 {
            assert_eq!(TokenType::from_nibble(val), TokenType::Plain);
        }
    }

    #[test]
    fn short_labels_are_non_empty() {
        let all = [
            TokenType::Plain,
            TokenType::Keyword,
            TokenType::String,
            TokenType::Comment,
            TokenType::Function,
            TokenType::Type,
            TokenType::Number,
            TokenType::Operator,
            TokenType::Punctuation,
            TokenType::Variable,
        ];
        for tt in &all {
            assert!(!tt.short_label().is_empty());
            assert!(!tt.name().is_empty());
        }
    }

    #[test]
    fn token_type_specific_values() {
        assert_eq!(TokenType::Plain as u8, 0x0);
        assert_eq!(TokenType::Keyword as u8, 0x1);
        assert_eq!(TokenType::String as u8, 0x2);
        assert_eq!(TokenType::Comment as u8, 0x3);
        assert_eq!(TokenType::Function as u8, 0x4);
        assert_eq!(TokenType::Type as u8, 0x5);
        assert_eq!(TokenType::Number as u8, 0x6);
        assert_eq!(TokenType::Operator as u8, 0x7);
        assert_eq!(TokenType::Punctuation as u8, 0x8);
        assert_eq!(TokenType::Variable as u8, 0x9);
    }
}
