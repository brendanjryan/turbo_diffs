//! Binary serialization of diff results into the wire format.
//!
//! Encodes a complete diff response as a sequence of tagged messages:
//!   Header → (Hunk → Line*)* → Done
//!
//! See `types.rs` for the full wire format specification.

use crate::diff::hunk::{DiffLine, Hunk};
use crate::wire::types::*;

/// Bundled default token theme (GitHub-like light/dark). Sent in the wire header unless overridden.
pub const DEFAULT_WIRE_THEME_CSS: &str = include_str!("default_theme.css");

/// Maximum UTF-8 bytes for `theme_css` in the header (cap for DoS safety).
pub const MAX_THEME_CSS_BYTES: u32 = 256 * 1024;

/// Encode the complete diff response into a binary byte vector.
///
/// Layout:
///   1. One Header message
///   2. For each hunk: one Hunk message, then one Line message per line
///   3. One Done message with timing info
#[allow(clippy::too_many_arguments)]
pub fn encode_response(
    lang_id: u8,
    old_line_count: u16,
    new_line_count: u16,
    theme_css: &str,
    hunks: &[Hunk],
    parse_us: u32,
    diff_us: u32,
    total_us: u32,
) -> Vec<u8> {
    // Pre-allocate a reasonable buffer
    let mut buf = Vec::with_capacity(4096 + theme_css.len());

    // --- Header (10 + theme bytes) ---
    encode_header(
        &mut buf,
        lang_id,
        old_line_count,
        new_line_count,
        theme_css,
    );

    // --- Hunks and their lines ---
    for hunk in hunks {
        encode_hunk(&mut buf, hunk);
        for line in &hunk.lines {
            encode_line(&mut buf, line);
        }
    }

    // --- Done (13 bytes) ---
    // [1] tag=0x04  [4] parse_us LE  [4] diff_us LE  [4] total_us LE
    encode_done(&mut buf, parse_us, diff_us, total_us);

    buf
}

/// Encode the Header message (TAG 0x01, 10 + theme_css bytes after tag).
///
/// ```text
/// [1] 0x01
/// [1] lang_id
/// [2] old_line_count (u16 LE)
/// [2] new_line_count (u16 LE)
/// [4] theme_css_len (u32 LE)
/// [N] theme_css (UTF-8)
/// ```
fn encode_header(
    buf: &mut Vec<u8>,
    lang_id: u8,
    old_line_count: u16,
    new_line_count: u16,
    theme_css: &str,
) {
    buf.push(TAG_HEADER);
    buf.push(lang_id);
    buf.extend_from_slice(&old_line_count.to_le_bytes());
    buf.extend_from_slice(&new_line_count.to_le_bytes());
    let mut bytes = theme_css.as_bytes();
    if bytes.len() > MAX_THEME_CSS_BYTES as usize {
        bytes = &bytes[..MAX_THEME_CSS_BYTES as usize];
    }
    buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    buf.extend_from_slice(bytes);
}

/// Encode a Hunk message (TAG 0x02, 9 bytes total).
///
/// ```text
/// [1] 0x02
/// [2] del_start  (u16 LE)
/// [2] del_count  (u16 LE)
/// [2] add_start  (u16 LE)
/// [2] add_count  (u16 LE)
/// ```
fn encode_hunk(buf: &mut Vec<u8>, hunk: &Hunk) {
    buf.push(TAG_HUNK);                              // byte 0: tag
    buf.extend_from_slice(&hunk.del_start.to_le_bytes()); // bytes 1-2
    buf.extend_from_slice(&hunk.del_count.to_le_bytes()); // bytes 3-4
    buf.extend_from_slice(&hunk.add_start.to_le_bytes()); // bytes 5-6
    buf.extend_from_slice(&hunk.add_count.to_le_bytes()); // bytes 7-8
}

/// Encode a Line message (TAG 0x03, variable length).
///
/// ```text
/// [1] 0x03
/// [1] side_flags: bits 0-1 = side (0/1/2), bit 2 = has_inline_change
/// [2] line_number (u16 LE)
/// [2] companion_line_number (u16 LE) — new-file line for context; FFFF if N/A
/// [2] token_count (u16 LE)
/// For each token:
///   [1] packed: high nibble = token_type, low nibble = length or 15
///   [0|2] optional u16 LE length if low nibble was 15
/// If has_inline_change:
///   [1] range_count (u8)
///   For each range:
///     [2] start_offset (u16 LE)
///     [2] end_offset (u16 LE)
/// ```
fn encode_line(buf: &mut Vec<u8>, line: &DiffLine) {
    buf.push(TAG_LINE); // byte 0: tag

    // byte 1: side_flags
    //   bits 0-1: side (Context=0, Deletion=1, Addition=2)
    //   bit 2: has_inline_change
    let has_inline = !line.inline_ranges.is_empty();
    let side_bits: u8 = line.side as u8; // LineSide repr matches 0,1,2
    let flags: u8 = side_bits | if has_inline { 0x04 } else { 0x00 };
    buf.push(flags);

    // bytes 2-3: line_number (u16 LE) — old index for ctx/del, new index for add
    buf.extend_from_slice(&line.line_number.to_le_bytes());

    // bytes 4-5: companion_line_number (u16 LE) — new index for ctx; 0xFFFF if absent
    const LINE_NO_COMPANION: u16 = 0xFFFF;
    let companion = line.companion_line_number.unwrap_or(LINE_NO_COMPANION);
    buf.extend_from_slice(&companion.to_le_bytes());

    // bytes 6-7: token_count (u16 LE)
    let token_count = line.parsed.tokens.len() as u16;
    buf.extend_from_slice(&token_count.to_le_bytes());

    // For each token: packed byte + optional extended length
    for token in &line.parsed.tokens {
        let tt = token.token_type as u8; // 4-bit token type
        let len = token.text.len();

        // Pack: high nibble = token_type, low nibble = length or 15
        // If length fits in 1..14, encode directly in low nibble.
        // If length is 0 or >= 15, use the escape: low nibble = 15, then u16 LE.
        if (1..=14).contains(&len) {
            let packed = (tt << 4) | (len as u8);
            buf.push(packed);
        } else {
            // Escape: low nibble = 0x0F, followed by u16 LE length
            let packed = (tt << 4) | 0x0F;
            buf.push(packed);
            buf.extend_from_slice(&(len as u16).to_le_bytes());
        }
    }

    // Inline change ranges (only if has_inline_change bit is set)
    if has_inline {
        let range_count = line.inline_ranges.len().min(255) as u8;
        buf.push(range_count);
        for range in line.inline_ranges.iter().take(255) {
            buf.extend_from_slice(&range.start.to_le_bytes());
            buf.extend_from_slice(&range.end.to_le_bytes());
        }
    }
}

/// Encode the Done message (TAG 0x04, 13 bytes total).
///
/// ```text
/// [1] 0x04
/// [4] parse_us  (u32 LE) — microseconds spent parsing
/// [4] diff_us   (u32 LE) — microseconds spent computing diff
/// [4] total_us  (u32 LE) — total wall-clock microseconds
/// ```
fn encode_done(buf: &mut Vec<u8>, parse_us: u32, diff_us: u32, total_us: u32) {
    buf.push(TAG_DONE);                            // byte 0: tag
    buf.extend_from_slice(&parse_us.to_le_bytes());  // bytes 1-4
    buf.extend_from_slice(&diff_us.to_le_bytes());   // bytes 5-8
    buf.extend_from_slice(&total_us.to_le_bytes());  // bytes 9-12
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::hunk::{DiffLine, Hunk, InlineRange, LineSide};
    use crate::parse::tree_sitter::{ParsedLine, TokenSpan};
    use crate::wire::debug::dump_binary;

    /// Helper: encode a single line inside a minimal hunk and dump to human-readable form.
    fn encode_and_dump_single_line(line: &DiffLine) -> String {
        let hunk = Hunk {
            del_start: 0, del_count: 1, add_start: 0, add_count: 1,
            lines: vec![line.clone()],
        };
        let buf = encode_response(0, 1, 1, "", &[hunk], 0, 0, 0);
        dump_binary(&buf)
    }

    fn make_parsed_line(text: &str, tokens: Vec<(&str, TokenType)>) -> ParsedLine {
        ParsedLine {
            text: text.to_string(),
            tokens: tokens
                .into_iter()
                .map(|(t, tt)| TokenSpan {
                    token_type: tt,
                    text: t.to_string(),
                })
                .collect(),
        }
    }

    #[test]
    fn header_message_starts_with_0x01() {
        let buf = encode_response(0, 10, 12, "", &[], 0, 0, 0);
        assert_eq!(buf[0], TAG_HEADER);
    }

    #[test]
    fn header_no_theme_is_10_bytes_plus_done() {
        // Header: 1 (tag) + 1 (lang) + 2 (old) + 2 (new) + 4 (theme_len=0) = 10
        // Done: 13
        let buf = encode_response(0, 10, 12, "", &[], 100, 200, 300);
        assert_eq!(buf.len(), 10 + 13);
        // Verify header fields
        assert_eq!(buf[0], 0x01); // tag
        assert_eq!(buf[1], 0);   // lang_id
        assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 10); // old_line_count
        assert_eq!(u16::from_le_bytes([buf[4], buf[5]]), 12); // new_line_count
        assert_eq!(u32::from_le_bytes([buf[6], buf[7], buf[8], buf[9]]), 0); // theme_css_len
    }

    #[test]
    fn header_with_theme_css() {
        let css = "body { color: red; }";
        let buf = encode_response(0, 5, 5, css, &[], 0, 0, 0);
        let theme_len = u32::from_le_bytes([buf[6], buf[7], buf[8], buf[9]]) as usize;
        assert_eq!(theme_len, css.len());
        let theme_bytes = &buf[10..10 + theme_len];
        assert_eq!(std::str::from_utf8(theme_bytes).unwrap(), css);
    }

    #[test]
    fn hunk_message_is_9_bytes() {
        let hunk = Hunk {
            del_start: 5,
            del_count: 3,
            add_start: 7,
            add_count: 4,
            lines: vec![],
        };
        let buf = encode_response(0, 10, 12, "", &[hunk], 0, 0, 0);
        // header(10) + hunk(9) + done(13) = 32
        assert_eq!(buf.len(), 10 + 9 + 13);
        // Hunk starts at offset 10
        assert_eq!(buf[10], TAG_HUNK);
        assert_eq!(u16::from_le_bytes([buf[11], buf[12]]), 5); // del_start
        assert_eq!(u16::from_le_bytes([buf[13], buf[14]]), 3); // del_count
        assert_eq!(u16::from_le_bytes([buf[15], buf[16]]), 7); // add_start
        assert_eq!(u16::from_le_bytes([buf[17], buf[18]]), 4); // add_count
    }

    #[test]
    fn done_message_is_13_bytes_starting_with_0x04() {
        let buf = encode_response(0, 0, 0, "", &[], 1000, 2000, 3000);
        // Last 13 bytes are the Done message
        let done_start = buf.len() - 13;
        assert_eq!(buf[done_start], TAG_DONE);
        let parse_us = u32::from_le_bytes([
            buf[done_start + 1], buf[done_start + 2], buf[done_start + 3], buf[done_start + 4],
        ]);
        let diff_us = u32::from_le_bytes([
            buf[done_start + 5], buf[done_start + 6], buf[done_start + 7], buf[done_start + 8],
        ]);
        let total_us = u32::from_le_bytes([
            buf[done_start + 9], buf[done_start + 10], buf[done_start + 11], buf[done_start + 12],
        ]);
        assert_eq!(parse_us, 1000);
        assert_eq!(diff_us, 2000);
        assert_eq!(total_us, 3000);
    }

    #[test]
    fn short_tokens_use_1_byte_packing() {
        // Token text length 1-14 fits in low nibble
        // Use encode_line directly to test packing without header/done offsets
        let line = DiffLine {
            side: LineSide::Context,
            line_number: 0,
            companion_line_number: Some(0),
            parsed: make_parsed_line("hello", vec![("hello", TokenType::Plain)]),
            inline_ranges: vec![],
        };
        // Use dump_binary round-trip to verify
        let output = encode_and_dump_single_line(&line);
        // "hello" is 5 chars, Plain type => "_:5"
        assert!(output.contains("_:5"), "expected _:5 for short token, got: {}", output);
    }

    #[test]
    fn long_tokens_use_3_byte_packing() {
        // Token text length >= 15 uses escape + u16 LE
        let long_text = "a".repeat(20);
        let line = DiffLine {
            side: LineSide::Addition,
            line_number: 0,
            companion_line_number: None,
            parsed: make_parsed_line(&long_text, vec![(&long_text, TokenType::Keyword)]),
            inline_ranges: vec![],
        };
        let output = encode_and_dump_single_line(&line);
        // 20 chars, Keyword type => "kw:20"
        assert!(output.contains("kw:20"), "expected kw:20 for long token, got: {}", output);
    }

    #[test]
    fn inline_ranges_encoded() {
        let line = DiffLine {
            side: LineSide::Deletion,
            line_number: 5,
            companion_line_number: None,
            parsed: make_parsed_line("hello", vec![("hello", TokenType::Plain)]),
            inline_ranges: vec![
                InlineRange { start: 1, end: 3 },
                InlineRange { start: 4, end: 5 },
            ],
        };
        let hunk = Hunk {
            del_start: 5, del_count: 1, add_start: 5, add_count: 0,
            lines: vec![line],
        };
        let buf = encode_response(0, 10, 10, "", &[hunk], 0, 0, 0);

        // Find the LINE: header(10) + hunk(9) = 19
        let line_start = 19;
        let flags = buf[line_start + 1];
        assert_eq!(flags & 0x04, 0x04, "has_inline bit should be set");
        assert_eq!(flags & 0x03, 1, "side should be Deletion(1)");
    }

    #[test]
    fn roundtrip_encode_then_dump() {
        let line = DiffLine {
            side: LineSide::Addition,
            line_number: 3,
            companion_line_number: None,
            parsed: make_parsed_line("const x = 1;", vec![
                ("const", TokenType::Keyword),
                (" ", TokenType::Plain),
                ("x", TokenType::Variable),
                (" ", TokenType::Plain),
                ("=", TokenType::Operator),
                (" ", TokenType::Plain),
                ("1", TokenType::Number),
                (";", TokenType::Punctuation),
            ]),
            inline_ranges: vec![InlineRange { start: 10, end: 11 }],
        };
        let hunk = Hunk {
            del_start: 3, del_count: 1, add_start: 3, add_count: 1,
            lines: vec![line],
        };
        let buf = encode_response(0, 5, 5, "", &[hunk], 100, 200, 300);
        let output = dump_binary(&buf);

        assert!(output.contains("HDR"), "should contain HDR line");
        assert!(output.contains("HUNK"), "should contain HUNK line");
        assert!(output.contains("LINE"), "should contain LINE line");
        assert!(output.contains("DONE"), "should contain DONE line");
        assert!(output.contains("add"), "should show addition side");
        assert!(output.contains("kw:5"), "should show keyword token of length 5");
        assert!(output.contains("var:1"), "should show variable token of length 1");
        assert!(output.contains("10..11"), "should show inline range");
    }

    #[test]
    fn zero_length_token_uses_escape() {
        // A zero-length token should use the escape mechanism.
        // Verify via dump_binary which decodes the length.
        let line = DiffLine {
            side: LineSide::Context,
            line_number: 0,
            companion_line_number: Some(0),
            parsed: make_parsed_line("", vec![("", TokenType::Plain)]),
            inline_ranges: vec![],
        };
        let output = encode_and_dump_single_line(&line);
        // Zero-length token: "_:0"
        assert!(output.contains("_:0"), "expected _:0 for zero-length token, got: {}", output);
    }
}
