//! Diff computation using `imara-diff` (Histogram algorithm).
//!
//! Takes two sets of parsed lines and produces a list of Hunks with context lines,
//! inline change ranges, and per-line token information.

use crate::cache::store::TokenCache;
use crate::cache::types::CachedFile;
use crate::diff::hunk::{DiffLine, Hunk, LineSide};
use crate::diff::inline;
use crate::parse::tree_sitter::{self, ParsedLine};
use imara_diff::intern::InternedInput;
use imara_diff::Algorithm;
use rayon::prelude::*;
use ::tree_sitter::Language;

/// Tag for a diff entry: equal, deleted, or inserted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeTag {
    Equal,
    Delete,
    Insert,
}

/// Number of unchanged context lines to include around each hunk.
const CONTEXT_LINES: usize = 3;

/// Smart diff: diff raw text first, then only parse changed lines with tree-sitter.
///
/// For large files with few changes this is dramatically faster because context
/// lines (the majority) skip tokenization entirely and get a single Plain token.
pub fn compute_diff_smart(
    old_content: &str,
    new_content: &str,
    language: Language,
) -> (Vec<ParsedLine>, Vec<ParsedLine>, Vec<Hunk>) {
    let old_line_count = old_content.lines().count();
    let new_line_count = new_content.lines().count();

    // 1. Fast line-level diff (Histogram algorithm via imara-diff)
    let entries = compute_diff_entries(old_content, new_content);

    // 2. Identify which lines appear in hunks (changed + context)
    let groups = group_into_hunks(&entries, old_line_count, new_line_count);

    let mut old_needed: Vec<bool> = vec![false; old_line_count];
    let mut new_needed: Vec<bool> = vec![false; new_line_count];
    for group in &groups {
        for entry in group {
            match entry.tag {
                ChangeTag::Equal => {
                    if let Some(oi) = entry.old_index { if oi < old_needed.len() { old_needed[oi] = true; } }
                    if let Some(ni) = entry.new_index { if ni < new_needed.len() { new_needed[ni] = true; } }
                }
                ChangeTag::Delete => {
                    if let Some(oi) = entry.old_index { if oi < old_needed.len() { old_needed[oi] = true; } }
                }
                ChangeTag::Insert => {
                    if let Some(ni) = entry.new_index { if ni < new_needed.len() { new_needed[ni] = true; } }
                }
            }
        }
    }

    // 3. Parse only needed lines with tree-sitter.
    // We parse the FULL file (tree-sitter needs complete source for correct CST)
    // but only materialize tokens for lines that appear in hunks.
    let old_parsed = tree_sitter::parse_source_selective(old_content, language.clone(), &old_needed);
    let new_parsed = tree_sitter::parse_source_selective(new_content, language, &new_needed);

    // 4. Build hunks using the parsed data
    let hunks = build_hunks_from_entries(&groups, &old_parsed, &new_parsed);

    (old_parsed, new_parsed, hunks)
}

/// Cache-aware diff: uses pre-parsed tokens from the cache, skipping tree-sitter
/// entirely on cache hit. Falls back to `compute_diff_smart` on miss.
///
/// This is the fastest path: if both files are cached, the only work is the
/// line-level diff + inline char diffs + selective materialization.
pub fn compute_diff_cached(
    old_content: &str,
    new_content: &str,
    filename: &str,
    language: Language,
    cache: &TokenCache,
) -> (Vec<ParsedLine>, Vec<ParsedLine>, Vec<Hunk>) {
    let old_cached = cache.get_or_parse(filename, old_content);
    let new_cached = cache.get_or_parse(filename, new_content);

    match (old_cached, new_cached) {
        (Some(old_cf), Some(new_cf)) => {
            diff_from_cached(&old_cf, &new_cf)
        }
        _ => {
            // Fallback to smart pipeline (shouldn't happen if cache is working)
            compute_diff_smart(old_content, new_content, language)
        }
    }
}

/// Diff two cached files. No tree-sitter parsing at all.
/// Materializes only the lines that appear in hunks, on demand.
fn diff_from_cached(
    old_cf: &CachedFile,
    new_cf: &CachedFile,
) -> (Vec<ParsedLine>, Vec<ParsedLine>, Vec<Hunk>) {
    // Rejoin lines for imara-diff (it tokenizes by lines internally)
    let old_content = old_cf.line_texts.join("\n");
    let new_content = new_cf.line_texts.join("\n");

    let entries = compute_diff_entries(&old_content, &new_content);

    let groups = group_into_hunks(&entries, old_cf.line_count(), new_cf.line_count());

    // Build hunks directly from cached data — materialize only referenced lines
    let hunks = build_hunks_from_cached(&groups, old_cf, new_cf);

    // Build minimal ParsedLine vecs (just line texts, no tokens needed outside hunks)
    let old_parsed: Vec<ParsedLine> = old_cf.line_texts.iter().map(|t| ParsedLine {
        text: t.clone(),
        tokens: Vec::new(),
    }).collect();
    let new_parsed: Vec<ParsedLine> = new_cf.line_texts.iter().map(|t| ParsedLine {
        text: t.clone(),
        tokens: Vec::new(),
    }).collect();

    (old_parsed, new_parsed, hunks)
}

/// Build hunks directly from cached files, materializing tokens on demand.
/// Only creates ParsedLine objects for lines that appear in the diff output.
fn build_hunks_from_cached(
    groups: &[Vec<&DiffEntry>],
    old_cf: &CachedFile,
    new_cf: &CachedFile,
) -> Vec<Hunk> {
    let materialize_line = |cf: &CachedFile, idx: usize| -> ParsedLine {
        let text = &cf.line_texts[idx];
        let tokens = &cf.line_tokens[idx];
        let spans: Vec<_> = tokens.iter().map(|tok| {
            let cs = tok.col_start as usize;
            let ce = (tok.col_end as usize).min(text.len());
            tree_sitter::TokenSpan {
                token_type: tok.token_type(),
                text: if ce > cs { text[cs..ce].to_string() } else { String::new() },
            }
        }).collect();
        ParsedLine { text: text.clone(), tokens: spans }
    };

    let empty_parsed = || ParsedLine { text: String::new(), tokens: Vec::new() };

    let mut hunks = Vec::new();
    for group in groups {
        let mut lines = Vec::new();
        let mut del_start = u16::MAX;
        let mut add_start = u16::MAX;
        let mut del_count: u16 = 0;
        let mut add_count: u16 = 0;
        let mut pending_dels: Vec<usize> = Vec::new();
        let mut pending_adds: Vec<usize> = Vec::new();

        for entry in group {
            match entry.tag {
                ChangeTag::Equal => {
                    apply_inline_pairs_in_place(&mut lines, &pending_dels, &pending_adds);
                    pending_dels.clear();
                    pending_adds.clear();

                    if let (Some(oi), Some(ni)) = (entry.old_index, entry.new_index) {
                        if del_start == u16::MAX { del_start = oi as u16; add_start = ni as u16; }
                        del_count += 1;
                        add_count += 1;
                        let parsed = if oi < old_cf.line_count() {
                            materialize_line(old_cf, oi)
                        } else { empty_parsed() };
                        lines.push(DiffLine {
                            side: LineSide::Context,
                            line_number: oi as u16,
                            companion_line_number: Some(ni as u16),
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                    }
                }
                ChangeTag::Delete => {
                    if let Some(oi) = entry.old_index {
                        if del_start == u16::MAX { del_start = oi as u16; add_start = entry.new_index.unwrap_or(0) as u16; }
                        del_count += 1;
                        let parsed = if oi < old_cf.line_count() { materialize_line(old_cf, oi) } else { empty_parsed() };
                        let idx = lines.len();
                        lines.push(DiffLine {
                            side: LineSide::Deletion,
                            line_number: oi as u16,
                            companion_line_number: None,
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                        pending_dels.push(idx);
                    }
                }
                ChangeTag::Insert => {
                    if let Some(ni) = entry.new_index {
                        if add_start == u16::MAX { add_start = ni as u16; if del_start == u16::MAX { del_start = entry.old_index.unwrap_or(0) as u16; } }
                        add_count += 1;
                        let parsed = if ni < new_cf.line_count() { materialize_line(new_cf, ni) } else { empty_parsed() };
                        let idx = lines.len();
                        lines.push(DiffLine {
                            side: LineSide::Addition,
                            line_number: ni as u16,
                            companion_line_number: None,
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                        pending_adds.push(idx);
                    }
                }
            }
        }

        apply_inline_pairs_in_place(&mut lines, &pending_dels, &pending_adds);
        if del_start == u16::MAX { del_start = 0; }
        if add_start == u16::MAX { add_start = 0; }
        hunks.push(Hunk { del_start, del_count, add_start, add_count, lines });
    }
    hunks
}

/// Compute inline diffs for paired del/add lines in parallel using rayon.
fn apply_inline_pairs_in_place(
    lines: &mut [DiffLine],
    del_indices: &[usize],
    add_indices: &[usize],
) {
    let pair_count = del_indices.len().min(add_indices.len());
    if pair_count == 0 {
        return;
    }

    // Extract text pairs first (can't borrow lines mutably and immutably)
    let text_pairs: Vec<(usize, usize, String, String)> = (0..pair_count)
        .filter_map(|i| {
            let del_idx = del_indices[i];
            let add_idx = add_indices[i];
            let old_text = &lines[del_idx].parsed.text;
            let new_text = &lines[add_idx].parsed.text;
            if !old_text.is_empty() && !new_text.is_empty() {
                Some((del_idx, add_idx, old_text.clone(), new_text.clone()))
            } else {
                None
            }
        })
        .collect();

    // Compute inline diffs in parallel
    let results: Vec<_> = text_pairs
        .par_iter()
        .map(|(_, _, old_text, new_text)| inline::compute_inline_ranges(old_text, new_text))
        .collect();

    // Apply results back
    for ((del_idx, add_idx, _, _), (del_r, add_r)) in text_pairs.iter().zip(results) {
        if !del_r.is_empty() { lines[*del_idx].inline_ranges = del_r; }
        if !add_r.is_empty() { lines[*add_idx].inline_ranges = add_r; }
    }
}

/// Original compute_diff — kept for backward compatibility and benchmarking.
pub fn compute_diff(old_lines: &[ParsedLine], new_lines: &[ParsedLine]) -> Vec<Hunk> {
    let old_content: String = old_lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
    let new_content: String = new_lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");

    let entries = compute_diff_entries(&old_content, &new_content);

    // Group into hunks with context
    let groups = group_into_hunks(&entries, old_lines.len(), new_lines.len());

    // Build Hunk structs with parsed line data and inline ranges
    let mut hunks = Vec::new();
    for group in groups {
        let mut lines = Vec::new();
        let mut del_start = u16::MAX;
        let mut add_start = u16::MAX;
        let mut del_count: u16 = 0;
        let mut add_count: u16 = 0;

        // Collect deletions and additions for inline pairing
        let mut pending_dels: Vec<usize> = Vec::new(); // indices into `lines`
        let mut pending_adds: Vec<usize> = Vec::new();

        for entry in &group {
            match entry.tag {
                ChangeTag::Equal => {
                    // Flush pending pairs before context
                    apply_inline_pairs(&mut lines, &pending_dels, &pending_adds, old_lines, new_lines);
                    pending_dels.clear();
                    pending_adds.clear();

                    // `line_number` in the wire format must index the correct source array on
                    // each side: Context uses oldLines[line_number] in the client (same as
                    // Deletion). Using only new_index broke context rows after hunks shifted
                    // old vs new line numbers.
                    if let (Some(oi), Some(ni)) = (entry.old_index, entry.new_index) {
                        let old_line_num = oi as u16;
                        if del_start == u16::MAX {
                            del_start = old_line_num;
                            add_start = ni as u16;
                        }
                        del_count += 1;
                        add_count += 1;
                        let parsed = if oi < old_lines.len() {
                            old_lines[oi].clone()
                        } else {
                            ParsedLine {
                                text: String::new(),
                                tokens: Vec::new(),
                            }
                        };
                        lines.push(DiffLine {
                            side: LineSide::Context,
                            line_number: old_line_num,
                            companion_line_number: Some(ni as u16),
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                    }
                }
                ChangeTag::Delete => {
                    if let Some(oi) = entry.old_index {
                        let line_num = oi as u16;
                        if del_start == u16::MAX {
                            del_start = line_num;
                            add_start = entry.new_index.unwrap_or(0) as u16;
                        }
                        del_count += 1;
                        let parsed = if oi < old_lines.len() {
                            old_lines[oi].clone()
                        } else {
                            ParsedLine {
                                text: String::new(),
                                tokens: Vec::new(),
                            }
                        };
                        let idx = lines.len();
                        lines.push(DiffLine {
                            side: LineSide::Deletion,
                            line_number: line_num,
                            companion_line_number: None,
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                        pending_dels.push(idx);
                    }
                }
                ChangeTag::Insert => {
                    if let Some(ni) = entry.new_index {
                        let line_num = ni as u16;
                        if add_start == u16::MAX {
                            add_start = line_num;
                            if del_start == u16::MAX {
                                del_start = entry.old_index.unwrap_or(0) as u16;
                            }
                        }
                        add_count += 1;
                        let parsed = if ni < new_lines.len() {
                            new_lines[ni].clone()
                        } else {
                            ParsedLine {
                                text: String::new(),
                                tokens: Vec::new(),
                            }
                        };
                        let idx = lines.len();
                        lines.push(DiffLine {
                            side: LineSide::Addition,
                            line_number: line_num,
                            companion_line_number: None,
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                        pending_adds.push(idx);
                    }
                }
            }
        }

        // Flush any remaining pairs
        apply_inline_pairs(&mut lines, &pending_dels, &pending_adds, old_lines, new_lines);

        if del_start == u16::MAX {
            del_start = 0;
        }
        if add_start == u16::MAX {
            add_start = 0;
        }

        hunks.push(Hunk {
            del_start,
            del_count,
            add_start,
            add_count,
            lines,
        });
    }

    hunks
}

struct DiffEntry {
    tag: ChangeTag,
    old_index: Option<usize>,
    new_index: Option<usize>,
}

/// Compute line-level diff entries using imara-diff's Histogram algorithm.
/// Accepts raw content strings — imara-diff tokenizes by lines internally.
/// Returns Equal/Delete/Insert entries with old/new line indices.
fn compute_diff_entries(old_content: &str, new_content: &str) -> Vec<DiffEntry> {
    // imara-diff's &str TokenSource splits by lines automatically
    let input = InternedInput::new(old_content, new_content);
    let old_count = input.before.len();

    let mut changes: Vec<(std::ops::Range<u32>, std::ops::Range<u32>)> = Vec::new();
    imara_diff::diff(
        Algorithm::Histogram,
        &input,
        |before: std::ops::Range<u32>, after: std::ops::Range<u32>| {
            changes.push((before, after));
        },
    );

    let mut entries = Vec::with_capacity(old_count + input.after.len());
    let mut old_pos: u32 = 0;
    let mut new_pos: u32 = 0;

    for (before, after) in &changes {
        // Equal section before this change
        while old_pos < before.start {
            entries.push(DiffEntry {
                tag: ChangeTag::Equal,
                old_index: Some(old_pos as usize),
                new_index: Some(new_pos as usize),
            });
            old_pos += 1;
            new_pos += 1;
        }
        // Deletions
        for i in before.start..before.end {
            entries.push(DiffEntry {
                tag: ChangeTag::Delete,
                old_index: Some(i as usize),
                new_index: None,
            });
        }
        // Insertions
        for i in after.start..after.end {
            entries.push(DiffEntry {
                tag: ChangeTag::Insert,
                old_index: None,
                new_index: Some(i as usize),
            });
        }
        old_pos = before.end;
        new_pos = after.end;
    }

    // Trailing equal section
    while (old_pos as usize) < old_count {
        entries.push(DiffEntry {
            tag: ChangeTag::Equal,
            old_index: Some(old_pos as usize),
            new_index: Some(new_pos as usize),
        });
        old_pos += 1;
        new_pos += 1;
    }

    entries
}

/// Group diff entries into hunks, including CONTEXT_LINES of surrounding context.
fn group_into_hunks(entries: &[DiffEntry], _old_len: usize, _new_len: usize) -> Vec<Vec<&DiffEntry>> {
    if entries.is_empty() {
        return Vec::new();
    }

    // Find indices of changed entries (non-Equal)
    let changed_indices: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.tag != ChangeTag::Equal)
        .map(|(i, _)| i)
        .collect();

    if changed_indices.is_empty() {
        return Vec::new();
    }

    // Build ranges: for each changed entry, include CONTEXT_LINES before and after
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &ci in &changed_indices {
        let start = ci.saturating_sub(CONTEXT_LINES);
        let end = (ci + CONTEXT_LINES + 1).min(entries.len());
        if let Some(last) = ranges.last_mut() {
            if start <= last.1 {
                // Merge overlapping ranges
                last.1 = last.1.max(end);
                continue;
            }
        }
        ranges.push((start, end));
    }

    // Collect entries for each range
    ranges
        .into_iter()
        .map(|(start, end)| entries[start..end].iter().collect())
        .collect()
}

/// Build hunks from pre-grouped entries using already-parsed line arrays.
/// Same logic as `compute_diff` but reuses the entries+groups we already computed.
fn build_hunks_from_entries(
    groups: &[Vec<&DiffEntry>],
    old_lines: &[ParsedLine],
    new_lines: &[ParsedLine],
) -> Vec<Hunk> {
    let mut hunks = Vec::new();
    for group in groups {
        let mut lines = Vec::new();
        let mut del_start = u16::MAX;
        let mut add_start = u16::MAX;
        let mut del_count: u16 = 0;
        let mut add_count: u16 = 0;
        let mut pending_dels: Vec<usize> = Vec::new();
        let mut pending_adds: Vec<usize> = Vec::new();

        for entry in group {
            match entry.tag {
                ChangeTag::Equal => {
                    apply_inline_pairs(&mut lines, &pending_dels, &pending_adds, old_lines, new_lines);
                    pending_dels.clear();
                    pending_adds.clear();

                    if let (Some(oi), Some(ni)) = (entry.old_index, entry.new_index) {
                        if del_start == u16::MAX {
                            del_start = oi as u16;
                            add_start = ni as u16;
                        }
                        del_count += 1;
                        add_count += 1;
                        let parsed = old_lines.get(oi).cloned().unwrap_or_else(|| ParsedLine { text: String::new(), tokens: Vec::new() });
                        lines.push(DiffLine {
                            side: LineSide::Context,
                            line_number: oi as u16,
                            companion_line_number: Some(ni as u16),
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                    }
                }
                ChangeTag::Delete => {
                    if let Some(oi) = entry.old_index {
                        if del_start == u16::MAX {
                            del_start = oi as u16;
                            add_start = entry.new_index.unwrap_or(0) as u16;
                        }
                        del_count += 1;
                        let parsed = old_lines.get(oi).cloned().unwrap_or_else(|| ParsedLine { text: String::new(), tokens: Vec::new() });
                        let idx = lines.len();
                        lines.push(DiffLine {
                            side: LineSide::Deletion,
                            line_number: oi as u16,
                            companion_line_number: None,
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                        pending_dels.push(idx);
                    }
                }
                ChangeTag::Insert => {
                    if let Some(ni) = entry.new_index {
                        if add_start == u16::MAX {
                            add_start = ni as u16;
                            if del_start == u16::MAX { del_start = entry.old_index.unwrap_or(0) as u16; }
                        }
                        add_count += 1;
                        let parsed = new_lines.get(ni).cloned().unwrap_or_else(|| ParsedLine { text: String::new(), tokens: Vec::new() });
                        let idx = lines.len();
                        lines.push(DiffLine {
                            side: LineSide::Addition,
                            line_number: ni as u16,
                            companion_line_number: None,
                            parsed,
                            inline_ranges: Vec::new(),
                        });
                        pending_adds.push(idx);
                    }
                }
            }
        }

        apply_inline_pairs(&mut lines, &pending_dels, &pending_adds, old_lines, new_lines);

        if del_start == u16::MAX { del_start = 0; }
        if add_start == u16::MAX { add_start = 0; }

        hunks.push(Hunk { del_start, del_count, add_start, add_count, lines });
    }
    hunks
}

/// For paired deletion/addition lines, compute inline char-level diffs in parallel.
fn apply_inline_pairs(
    lines: &mut [DiffLine],
    del_indices: &[usize],
    add_indices: &[usize],
    _old_lines: &[ParsedLine],
    _new_lines: &[ParsedLine],
) {
    let pair_count = del_indices.len().min(add_indices.len());
    if pair_count == 0 {
        return;
    }

    // Extract text pairs first (can't borrow lines mutably and immutably)
    let text_pairs: Vec<(usize, usize, String, String)> = (0..pair_count)
        .filter_map(|i| {
            let del_idx = del_indices[i];
            let add_idx = add_indices[i];
            let old_text = &lines[del_idx].parsed.text;
            let new_text = &lines[add_idx].parsed.text;
            if !old_text.is_empty() && !new_text.is_empty() {
                Some((del_idx, add_idx, old_text.clone(), new_text.clone()))
            } else {
                None
            }
        })
        .collect();

    // Compute inline diffs in parallel
    let results: Vec<_> = text_pairs
        .par_iter()
        .map(|(_, _, old_text, new_text)| inline::compute_inline_ranges(old_text, new_text))
        .collect();

    // Apply results back
    for ((del_idx, add_idx, _, _), (del_r, add_r)) in text_pairs.iter().zip(results) {
        if !del_r.is_empty() { lines[*del_idx].inline_ranges = del_r; }
        if !add_r.is_empty() { lines[*add_idx].inline_ranges = add_r; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::tree_sitter::{parse_source, ParsedLine, TokenSpan};
    use crate::wire::types::TokenType;

    fn ts_lang() -> Language {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    }

    fn plain_line(text: &str) -> ParsedLine {
        ParsedLine {
            text: text.to_string(),
            tokens: vec![TokenSpan {
                token_type: TokenType::Plain,
                text: text.to_string(),
            }],
        }
    }

    #[test]
    fn identical_files_produce_no_hunks() {
        let src = "const x = 1;\nconst y = 2;\n";
        let old = parse_source(src, ts_lang());
        let new = parse_source(src, ts_lang());
        let hunks = compute_diff(&old, &new);
        assert!(hunks.is_empty(), "identical files should produce no hunks");
    }

    #[test]
    fn simple_one_line_change() {
        let old = vec![plain_line("aaa"), plain_line("bbb"), plain_line("ccc")];
        let new = vec![plain_line("aaa"), plain_line("BBB"), plain_line("ccc")];
        let hunks = compute_diff(&old, &new);
        assert_eq!(hunks.len(), 1);

        let hunk = &hunks[0];
        // Should contain the changed line plus context
        let has_del = hunk.lines.iter().any(|l| l.side == LineSide::Deletion);
        let has_add = hunk.lines.iter().any(|l| l.side == LineSide::Addition);
        assert!(has_del, "hunk should have a deletion");
        assert!(has_add, "hunk should have an addition");
    }

    #[test]
    fn context_lines_are_included() {
        let mut old_lines = Vec::new();
        let mut new_lines = Vec::new();
        for i in 0..20 {
            old_lines.push(plain_line(&format!("line {}", i)));
            new_lines.push(plain_line(&format!("line {}", i)));
        }
        // Change line 10
        new_lines[10] = plain_line("CHANGED");

        let hunks = compute_diff(&old_lines, &new_lines);
        assert_eq!(hunks.len(), 1);

        let ctx_lines: Vec<_> = hunks[0].lines.iter().filter(|l| l.side == LineSide::Context).collect();
        // Should have up to 3 context lines before and 3 after
        assert!(!ctx_lines.is_empty(), "should have context lines");
        assert!(ctx_lines.len() <= 6, "should have at most 6 context lines");
    }

    #[test]
    fn deletions_and_additions_have_correct_line_numbers() {
        let old = vec![plain_line("aaa"), plain_line("bbb"), plain_line("ccc")];
        let new = vec![plain_line("aaa"), plain_line("ccc")];
        let hunks = compute_diff(&old, &new);
        assert_eq!(hunks.len(), 1);

        let del_line = hunks[0].lines.iter().find(|l| l.side == LineSide::Deletion).unwrap();
        assert_eq!(del_line.line_number, 1, "deleted line should be index 1");
    }

    #[test]
    fn multiple_hunks_for_distant_changes() {
        let mut old_lines = Vec::new();
        let mut new_lines = Vec::new();
        for i in 0..30 {
            old_lines.push(plain_line(&format!("line {}", i)));
            new_lines.push(plain_line(&format!("line {}", i)));
        }
        // Change lines far apart (0 and 29)
        new_lines[0] = plain_line("CHANGED_START");
        new_lines[29] = plain_line("CHANGED_END");

        let hunks = compute_diff(&old_lines, &new_lines);
        assert!(
            hunks.len() >= 2,
            "distant changes should produce multiple hunks, got {}",
            hunks.len()
        );
    }

    #[test]
    fn compute_diff_smart_produces_hunks_for_changed_content() {
        let old_src = "const x = 1;\nconst y = 2;\nconst z = 3;";
        let new_src = "const x = 1;\nconst y = 99;\nconst z = 3;";
        let lang = ts_lang();

        let (_, _, smart_hunks) = compute_diff_smart(old_src, new_src, lang.clone());

        // Should produce exactly one hunk
        assert_eq!(smart_hunks.len(), 1, "expected 1 hunk from smart diff");

        // The hunk should have a deletion and an addition
        let hunk = &smart_hunks[0];
        let has_del = hunk.lines.iter().any(|l| l.side == LineSide::Deletion);
        let has_add = hunk.lines.iter().any(|l| l.side == LineSide::Addition);
        assert!(has_del, "smart diff hunk should have deletion");
        assert!(has_add, "smart diff hunk should have addition");
    }

    #[test]
    fn addition_only() {
        let old = vec![plain_line("aaa")];
        let new = vec![plain_line("aaa"), plain_line("bbb")];
        let hunks = compute_diff(&old, &new);
        assert_eq!(hunks.len(), 1);
        let add_line = hunks[0].lines.iter().find(|l| l.side == LineSide::Addition).unwrap();
        assert_eq!(add_line.parsed.text, "bbb");
    }

    #[test]
    fn deletion_only() {
        let old = vec![plain_line("aaa"), plain_line("bbb")];
        let new = vec![plain_line("aaa")];
        let hunks = compute_diff(&old, &new);
        assert_eq!(hunks.len(), 1);
        let del_line = hunks[0].lines.iter().find(|l| l.side == LineSide::Deletion).unwrap();
        assert_eq!(del_line.parsed.text, "bbb");
    }

    #[test]
    fn empty_files() {
        let old: Vec<ParsedLine> = vec![];
        let new: Vec<ParsedLine> = vec![];
        let hunks = compute_diff(&old, &new);
        assert!(hunks.is_empty());
    }

    #[test]
    fn smart_diff_identical_files() {
        let src = "const x = 1;\nconst y = 2;\n";
        let (_, _, hunks) = compute_diff_smart(src, src, ts_lang());
        assert!(hunks.is_empty());
    }

    #[test]
    fn inline_ranges_computed_for_paired_changes() {
        let old = vec![plain_line("const x = 1;")];
        let new = vec![plain_line("const x = 2;")];
        let hunks = compute_diff(&old, &new);
        assert_eq!(hunks.len(), 1);

        // Both the deletion and addition should have inline ranges
        let del_line = hunks[0].lines.iter().find(|l| l.side == LineSide::Deletion).unwrap();
        let add_line = hunks[0].lines.iter().find(|l| l.side == LineSide::Addition).unwrap();
        assert!(!del_line.inline_ranges.is_empty(), "deletion should have inline ranges");
        assert!(!add_line.inline_ranges.is_empty(), "addition should have inline ranges");
    }

    /// Regression: cached pipeline context lines must have proper syntax tokens,
    /// not a single Plain token covering the whole line. Without this fix,
    /// context lines lose syntax highlighting in the Turbo panel.
    #[test]
    fn cached_context_lines_have_syntax_tokens() {
        let cache = TokenCache::new(
            std::env::temp_dir().join(format!("turbo_diffs_test_ctx_{}", std::process::id())),
            100,
        );

        let old_src = "interface Task {\n  done: boolean;\n  name: string;\n}\n";
        let new_src = "interface Task {\n  done: boolean;\n  name: string;\n  age: number;\n}\n";

        let (_, _, hunks) = compute_diff_cached(old_src, new_src, "test.ts", ts_lang(), &cache);
        assert!(!hunks.is_empty(), "should produce hunks");

        // Find context lines (Equal lines within the hunk)
        let ctx_lines: Vec<_> = hunks[0]
            .lines
            .iter()
            .filter(|l| l.side == LineSide::Context)
            .collect();

        for ctx in &ctx_lines {
            if ctx.parsed.text.trim().is_empty() {
                continue; // Skip empty lines
            }
            // Context lines must NOT be a single Plain token (the old bug)
            let is_single_plain = ctx.parsed.tokens.len() == 1
                && ctx.parsed.tokens[0].token_type == TokenType::Plain
                && ctx.parsed.tokens[0].text == ctx.parsed.text;
            assert!(
                !is_single_plain,
                "context line {:?} should have syntax tokens, not a single Plain token. tokens: {:?}",
                ctx.parsed.text, ctx.parsed.tokens
            );
        }

        // Specifically check that "  done: boolean;" has a Type token for "boolean"
        let boolean_line = hunks[0]
            .lines
            .iter()
            .find(|l| l.parsed.text.contains("boolean"))
            .expect("should have a line containing 'boolean'");
        // tree-sitter-highlight classifies `boolean` as type.builtin → Type
        let has_type_token = boolean_line
            .parsed
            .tokens
            .iter()
            .any(|t| t.text == "boolean" && t.token_type == TokenType::Type);
        assert!(
            has_type_token,
            "'boolean' in cached context line must be Type, tokens: {:?}",
            boolean_line.parsed.tokens
        );

        cache.clear();
    }
}
