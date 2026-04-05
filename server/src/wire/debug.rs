//! Debug decoder: reads binary wire format from a byte slice and prints
//! human-readable output.
//!
//! Used by the `--dump` CLI mode: reads binary from stdin and prints lines like:
//!   HDR lang=typescript old=142 new=148
//!   HUNK del@10+5 add@10+7
//!   LINE add #12 [kw:6 _:1 fn:6 p:1 str:13 p:1] change=[4..12]
//!   DONE parse=1200us diff=340us total=1680us

use crate::wire::types::*;
use std::fmt::Write;

/// Decode a complete binary message stream and return a human-readable string.
pub fn dump_binary(data: &[u8]) -> String {
    let mut output = String::new();
    let mut pos = 0;

    while pos < data.len() {
        let tag = data[pos];
        pos += 1;

        match tag {
            TAG_HEADER => {
                // Header: [1] lang_id [2] old_line_count [2] new_line_count [4] theme_css_len + UTF-8
                if pos + 9 > data.len() {
                    writeln!(output, "HDR <truncated>").unwrap();
                    break;
                }
                let lang_id = data[pos];
                pos += 1;
                let old_lines = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;
                let new_lines = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;
                let theme_len = u32::from_le_bytes([
                    data[pos],
                    data[pos + 1],
                    data[pos + 2],
                    data[pos + 3],
                ]) as usize;
                pos += 4;

                if pos + theme_len > data.len() {
                    writeln!(output, "HDR <truncated theme>").unwrap();
                    break;
                }
                pos += theme_len;

                let lang_name = match lang_id {
                    0 => "typescript",
                    _ => "unknown",
                };
                writeln!(
                    output,
                    "HDR lang={lang_name} old={old_lines} new={new_lines} theme={theme_len}B"
                )
                .unwrap();
            }

            TAG_HUNK => {
                // Hunk: [2] del_start [2] del_count [2] add_start [2] add_count
                if pos + 8 > data.len() {
                    writeln!(output, "HUNK <truncated>").unwrap();
                    break;
                }
                let del_start = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;
                let del_count = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;
                let add_start = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;
                let add_count = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;

                writeln!(
                    output,
                    "HUNK del@{del_start}+{del_count} add@{add_start}+{add_count}"
                )
                .unwrap();
            }

            TAG_LINE => {
                // Line: [1] side_flags [2] line_number [2] companion [2] token_count ...
                if pos + 7 > data.len() {
                    writeln!(output, "LINE <truncated>").unwrap();
                    break;
                }

                let flags = data[pos];
                pos += 1;
                let side_bits = flags & 0x03;
                let has_inline = (flags & 0x04) != 0;

                let side_str = match side_bits {
                    0 => "ctx",
                    1 => "del",
                    2 => "add",
                    _ => "???",
                };

                let line_number = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;
                let companion = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;
                let token_count = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;

                // Read tokens
                let mut token_strs: Vec<String> = Vec::new();
                for _ in 0..token_count {
                    if pos >= data.len() {
                        break;
                    }
                    let packed = data[pos];
                    pos += 1;

                    let tt_nibble = (packed >> 4) & 0x0F;
                    let len_nibble = packed & 0x0F;

                    let length: u16 = if len_nibble < 15 {
                        len_nibble as u16
                    } else {
                        if pos + 2 > data.len() {
                            break;
                        }
                        let l = u16::from_le_bytes([data[pos], data[pos + 1]]);
                        pos += 2;
                        l
                    };

                    let tt = TokenType::from_nibble(tt_nibble);
                    token_strs.push(format!("{}:{}", tt.short_label(), length));
                }

                let tokens_display = token_strs.join(" ");

                // Read inline ranges if present
                let mut range_strs: Vec<String> = Vec::new();
                if has_inline
                    && pos < data.len() {
                        let range_count = data[pos];
                        pos += 1;
                        for _ in 0..range_count {
                            if pos + 4 > data.len() {
                                break;
                            }
                            let start = u16::from_le_bytes([data[pos], data[pos + 1]]);
                            pos += 2;
                            let end = u16::from_le_bytes([data[pos], data[pos + 1]]);
                            pos += 2;
                            range_strs.push(format!("{start}..{end}"));
                        }
                    }

                const NO_COMP: u16 = 0xFFFF;
                let num_display = if side_bits == 0 && companion != NO_COMP {
                    format!("#{line_number}/{companion}")
                } else {
                    format!("#{line_number}")
                };
                let mut line_str = format!("LINE {side_str} {num_display} [{tokens_display}]");
                if !range_strs.is_empty() {
                    write!(line_str, " change=[{}]", range_strs.join(", ")).unwrap();
                }
                writeln!(output, "{line_str}").unwrap();
            }

            TAG_DONE => {
                // Done: [4] parse_us [4] diff_us [4] total_us
                if pos + 12 > data.len() {
                    writeln!(output, "DONE <truncated>").unwrap();
                    break;
                }
                let parse_us = u32::from_le_bytes([
                    data[pos],
                    data[pos + 1],
                    data[pos + 2],
                    data[pos + 3],
                ]);
                pos += 4;
                let diff_us = u32::from_le_bytes([
                    data[pos],
                    data[pos + 1],
                    data[pos + 2],
                    data[pos + 3],
                ]);
                pos += 4;
                let total_us = u32::from_le_bytes([
                    data[pos],
                    data[pos + 1],
                    data[pos + 2],
                    data[pos + 3],
                ]);
                pos += 4;

                writeln!(
                    output,
                    "DONE parse={parse_us}us diff={diff_us}us total={total_us}us"
                )
                .unwrap();
            }

            unknown => {
                writeln!(output, "UNKNOWN tag=0x{unknown:02X} at offset {}", pos - 1).unwrap();
                break;
            }
        }
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_binary_produces_empty_string() {
        let result = dump_binary(&[]);
        assert_eq!(result, "");
    }

    #[test]
    fn dump_header_only() {
        // Manually encode a header: tag=0x01, lang=0, old=10, new=12, theme_len=0
        let mut data = vec![0x01, 0x00];
        data.extend_from_slice(&10u16.to_le_bytes());
        data.extend_from_slice(&12u16.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());

        let output = dump_binary(&data);
        assert!(output.contains("HDR lang=typescript old=10 new=12 theme=0B"));
    }

    #[test]
    fn dump_hunk() {
        let mut data = vec![TAG_HUNK];
        data.extend_from_slice(&5u16.to_le_bytes());  // del_start
        data.extend_from_slice(&3u16.to_le_bytes());  // del_count
        data.extend_from_slice(&7u16.to_le_bytes());  // add_start
        data.extend_from_slice(&4u16.to_le_bytes());  // add_count

        let output = dump_binary(&data);
        assert!(output.contains("HUNK del@5+3 add@7+4"), "got: {}", output);
    }

    #[test]
    fn dump_done() {
        let mut data = vec![TAG_DONE];
        data.extend_from_slice(&1200u32.to_le_bytes());
        data.extend_from_slice(&340u32.to_le_bytes());
        data.extend_from_slice(&1680u32.to_le_bytes());

        let output = dump_binary(&data);
        assert!(output.contains("DONE parse=1200us diff=340us total=1680us"), "got: {}", output);
    }

    #[test]
    fn dump_line_context_with_companion() {
        let mut data = vec![TAG_LINE];
        data.push(0x00); // side=context(0), no inline
        data.extend_from_slice(&5u16.to_le_bytes());     // line_number
        data.extend_from_slice(&6u16.to_le_bytes());     // companion
        data.extend_from_slice(&1u16.to_le_bytes());     // token_count = 1
        // One token: plain, length 4 => packed = (0 << 4) | 4 = 0x04
        data.push(0x04);

        let output = dump_binary(&data);
        assert!(output.contains("ctx"), "got: {}", output);
        assert!(output.contains("#5/6"), "should show companion, got: {}", output);
        assert!(output.contains("_:4"), "should show plain token length 4, got: {}", output);
    }

    #[test]
    fn dump_line_with_inline_ranges() {
        let mut data = vec![TAG_LINE];
        data.push(0x05); // side=deletion(1), has_inline(0x04)
        data.extend_from_slice(&3u16.to_le_bytes());     // line_number
        data.extend_from_slice(&0xFFFFu16.to_le_bytes()); // no companion
        data.extend_from_slice(&0u16.to_le_bytes());     // token_count = 0
        // inline ranges
        data.push(1); // range_count = 1
        data.extend_from_slice(&4u16.to_le_bytes()); // start
        data.extend_from_slice(&12u16.to_le_bytes()); // end

        let output = dump_binary(&data);
        assert!(output.contains("del"), "got: {}", output);
        assert!(output.contains("4..12"), "should contain inline range, got: {}", output);
    }

    #[test]
    fn dump_unknown_tag() {
        let data = vec![0xFF];
        let output = dump_binary(&data);
        assert!(output.contains("UNKNOWN tag=0xFF"), "got: {}", output);
    }

    #[test]
    fn dump_truncated_header() {
        // Only 3 bytes after tag — not enough for a full header
        let data = vec![TAG_HEADER, 0x00, 0x01];
        let output = dump_binary(&data);
        assert!(output.contains("truncated"), "got: {}", output);
    }

    #[test]
    fn full_response_roundtrips() {
        use crate::wire::serialize::encode_response;
        use crate::diff::hunk::{DiffLine, Hunk, InlineRange, LineSide};
        use crate::parse::tree_sitter::{ParsedLine, TokenSpan};

        let line = DiffLine {
            side: LineSide::Deletion,
            line_number: 2,
            companion_line_number: None,
            parsed: ParsedLine {
                text: "let x = 5;".to_string(),
                tokens: vec![
                    TokenSpan { token_type: TokenType::Keyword, text: "let".to_string() },
                    TokenSpan { token_type: TokenType::Plain, text: " ".to_string() },
                    TokenSpan { token_type: TokenType::Variable, text: "x".to_string() },
                    TokenSpan { token_type: TokenType::Plain, text: " ".to_string() },
                    TokenSpan { token_type: TokenType::Operator, text: "=".to_string() },
                    TokenSpan { token_type: TokenType::Plain, text: " ".to_string() },
                    TokenSpan { token_type: TokenType::Number, text: "5".to_string() },
                    TokenSpan { token_type: TokenType::Punctuation, text: ";".to_string() },
                ],
            },
            inline_ranges: vec![InlineRange { start: 8, end: 9 }],
        };
        let hunk = Hunk {
            del_start: 2, del_count: 1, add_start: 2, add_count: 0,
            lines: vec![line],
        };
        let buf = encode_response(0, 100, 50, "", &[hunk], 500, 300, 900);
        let output = dump_binary(&buf);

        // Verify all sections present
        assert!(output.contains("HDR"), "missing HDR");
        assert!(output.contains("HUNK del@2+1 add@2+0"), "missing HUNK, got: {}", output);
        assert!(output.contains("LINE del #2"), "missing LINE, got: {}", output);
        assert!(output.contains("kw:3"), "missing keyword token, got: {}", output);
        assert!(output.contains("num:1"), "missing number token, got: {}", output);
        assert!(output.contains("8..9"), "missing inline range, got: {}", output);
        assert!(output.contains("DONE parse=500us diff=300us total=900us"), "missing DONE, got: {}", output);
    }

    #[test]
    fn long_token_in_line() {
        // Test a token with length >= 15 that uses escape encoding
        let mut data = vec![TAG_LINE];
        data.push(0x02); // side=addition(2), no inline
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&0xFFFFu16.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes()); // 1 token
        // Token: keyword type, escape length
        data.push((0x01 << 4) | 0x0F); // keyword, escape
        data.extend_from_slice(&20u16.to_le_bytes()); // length = 20

        let output = dump_binary(&data);
        assert!(output.contains("kw:20"), "should decode long token, got: {}", output);
    }
}
