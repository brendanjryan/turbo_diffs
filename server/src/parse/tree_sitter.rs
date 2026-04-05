//! Parse source code with tree-sitter-highlight and extract semantic token spans.
//!
//! Uses the official `tree-sitter-highlight` crate with community-maintained
//! `highlights.scm` query files instead of manual node-kind matching.
//! This produces the same highlight categories as Neovim, Zed, and Helix.

use crate::wire::types::TokenType;
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

/// A single semantic token within a line.
#[derive(Debug, Clone)]
pub struct TokenSpan {
    pub token_type: TokenType,
    pub text: String,
}

/// A parsed line: its original text plus the sequence of token spans.
#[derive(Debug, Clone)]
pub struct ParsedLine {
    pub text: String,
    pub tokens: Vec<TokenSpan>,
}

// ---------------------------------------------------------------------------
// Highlight name → TokenType mapping
// ---------------------------------------------------------------------------

/// The highlight names we recognize, in index order.
/// `HighlightConfiguration::configure()` maps query captures to these indices.
const HIGHLIGHT_NAMES: &[&str] = &[
    "keyword",              //  0
    "string",               //  1
    "string.special",       //  2
    "comment",              //  3
    "function",             //  4
    "function.builtin",     //  5
    "function.method",      //  6
    "constructor",          //  7
    "type",                 //  8
    "type.builtin",         //  9
    "number",               // 10
    "operator",             // 11
    "punctuation",          // 12
    "punctuation.bracket",  // 13
    "punctuation.delimiter",// 14
    "punctuation.special",  // 15
    "variable",             // 16
    "variable.builtin",     // 17
    "variable.parameter",   // 18
    "variable.member",      // 19
    "property",             // 20
    "property.builtin",     // 21
    "constant",             // 22
    "constant.builtin",     // 23
    "embedded",             // 24
    "escape",               // 25
    "attribute",            // 26
    "tag",                  // 27
    "boolean",              // 28
    "module",               // 29
];

/// Map a Highlight(index) to our compact TokenType.
fn highlight_to_token_type(index: usize) -> TokenType {
    match index {
        0           => TokenType::Keyword,     // keyword
        1 | 2 | 25  => TokenType::String,      // string, string.special, escape
        3           => TokenType::Comment,     // comment
        4..=7       => TokenType::Function,    // function.*, constructor
        8 | 9       => TokenType::Type,        // type, type.builtin
        10          => TokenType::Number,      // number
        11          => TokenType::Operator,    // operator
        12..=15     => TokenType::Punctuation, // punctuation.*
        16..=23     => TokenType::Variable,    // variable.*, property.*, constant.*
        26 | 29     => TokenType::Variable,    // attribute, module
        27 | 28     => TokenType::Keyword,     // tag, boolean
        _           => TokenType::Plain,
    }
}

// ---------------------------------------------------------------------------
// Language configuration (lazy-initialized, immutable after init)
// ---------------------------------------------------------------------------

use std::sync::OnceLock;

static TS_CONFIG: OnceLock<HighlightConfiguration> = OnceLock::new();
static TSX_CONFIG: OnceLock<HighlightConfiguration> = OnceLock::new();

fn get_ts_config() -> &'static HighlightConfiguration {
    TS_CONFIG.get_or_init(|| {
        let highlights = format!(
            "{}\n{}",
            tree_sitter_javascript::HIGHLIGHT_QUERY,
            tree_sitter_typescript::HIGHLIGHTS_QUERY,
        );
        let locals = format!(
            "{}\n{}",
            tree_sitter_javascript::LOCALS_QUERY,
            tree_sitter_typescript::LOCALS_QUERY,
        );
        let lang: tree_sitter::Language = tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into();
        let mut cfg = HighlightConfiguration::new(
            lang, "typescript", &highlights,
            tree_sitter_javascript::INJECTIONS_QUERY, &locals,
        ).expect("failed to create TS highlight config");
        cfg.configure(HIGHLIGHT_NAMES);
        cfg
    })
}

fn get_tsx_config() -> &'static HighlightConfiguration {
    TSX_CONFIG.get_or_init(|| {
        let highlights = format!(
            "{}\n{}\n{}",
            tree_sitter_javascript::HIGHLIGHT_QUERY,
            tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
            tree_sitter_typescript::HIGHLIGHTS_QUERY,
        );
        let locals = format!(
            "{}\n{}",
            tree_sitter_javascript::LOCALS_QUERY,
            tree_sitter_typescript::LOCALS_QUERY,
        );
        let lang: tree_sitter::Language = tree_sitter_typescript::LANGUAGE_TSX.into();
        let mut cfg = HighlightConfiguration::new(
            lang, "tsx", &highlights,
            tree_sitter_javascript::INJECTIONS_QUERY, &locals,
        ).expect("failed to create TSX highlight config");
        cfg.configure(HIGHLIGHT_NAMES);
        cfg
    })
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Parse `source` and return one `ParsedLine` per line with syntax-highlighted tokens.
pub fn parse_source(source: &str, language: tree_sitter::Language) -> Vec<ParsedLine> {
    let ts_lang: tree_sitter::Language = tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into();
    let tsx_lang: tree_sitter::Language = tree_sitter_typescript::LANGUAGE_TSX.into();

    let config = if language == ts_lang {
        get_ts_config()
    } else if language == tsx_lang {
        get_tsx_config()
    } else {
        return plain_text_lines(source);
    };

    let mut highlighter = Highlighter::new();
    let events = match highlighter.highlight(config, source.as_bytes(), None, |_| None) {
        Ok(iter) => iter,
        Err(_) => return plain_text_lines(source),
    };

    events_to_parsed_lines(source, events)
}

/// Parse full file but only keep token details for lines where `needed[i]` is true.
pub fn parse_source_selective(
    source: &str,
    language: tree_sitter::Language,
    needed: &[bool],
) -> Vec<ParsedLine> {
    let mut lines = parse_source(source, language);
    for (i, line) in lines.iter_mut().enumerate() {
        if !needed.get(i).copied().unwrap_or(false) && !line.text.is_empty() {
            line.tokens = vec![TokenSpan {
                token_type: TokenType::Plain,
                text: line.text.clone(),
            }];
        }
    }
    lines
}

// ---------------------------------------------------------------------------
// Internal: convert highlight events → ParsedLines
// ---------------------------------------------------------------------------

fn events_to_parsed_lines(
    source: &str,
    events: impl Iterator<Item = Result<HighlightEvent, tree_sitter_highlight::Error>>,
) -> Vec<ParsedLine> {
    // Pre-compute line byte ranges
    let mut line_ranges: Vec<(usize, usize)> = Vec::new();
    let mut pos = 0;
    for line in source.lines() {
        line_ranges.push((pos, pos + line.len()));
        pos += line.len() + 1; // +1 for '\n'
    }
    if source.ends_with('\n') {
        line_ranges.push((source.len(), source.len()));
    }
    if line_ranges.is_empty() {
        line_ranges.push((0, 0));
    }

    let total_lines = line_ranges.len();
    let mut line_tokens: Vec<Vec<TokenSpan>> = (0..total_lines).map(|_| Vec::new()).collect();

    let mut current_type = TokenType::Plain;
    let mut type_stack: Vec<TokenType> = Vec::new();

    for event in events {
        match event {
            Ok(HighlightEvent::Source { start, end }) => {
                emit_tokens(source, &line_ranges, &mut line_tokens, start, end, current_type);
            }
            Ok(HighlightEvent::HighlightStart(h)) => {
                type_stack.push(current_type);
                current_type = highlight_to_token_type(h.0);
            }
            Ok(HighlightEvent::HighlightEnd) => {
                current_type = type_stack.pop().unwrap_or(TokenType::Plain);
            }
            Err(_) => break,
        }
    }

    let lines_vec: Vec<&str> = source.lines().collect();
    let mut result = Vec::with_capacity(total_lines);
    for (i, tokens) in line_tokens.into_iter().enumerate() {
        let text = lines_vec.get(i).unwrap_or(&"").to_string();
        let final_tokens = if tokens.is_empty() && !text.is_empty() {
            vec![TokenSpan { token_type: TokenType::Plain, text: text.clone() }]
        } else {
            tokens
        };
        result.push(ParsedLine { text, tokens: final_tokens });
    }
    result
}

/// Emit token spans for a byte range, splitting across line boundaries.
fn emit_tokens(
    source: &str,
    line_ranges: &[(usize, usize)],
    line_tokens: &mut [Vec<TokenSpan>],
    start: usize,
    end: usize,
    token_type: TokenType,
) {
    if start >= end { return; }
    for (idx, &(ls, le)) in line_ranges.iter().enumerate() {
        if ls >= end { break; }
        let s = start.max(ls);
        let e = end.min(le);
        if s < e {
            line_tokens[idx].push(TokenSpan {
                token_type,
                text: source[s..e].to_string(),
            });
        }
    }
}

fn plain_text_lines(source: &str) -> Vec<ParsedLine> {
    source.lines().map(|line| ParsedLine {
        text: line.to_string(),
        tokens: if line.is_empty() { Vec::new() } else {
            vec![TokenSpan { token_type: TokenType::Plain, text: line.to_string() }]
        },
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts_lang() -> tree_sitter::Language {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    }

    #[test]
    fn parse_source_returns_correct_line_count() {
        let src = "const x = 1;\nlet y = 2;\nreturn x + y;\n";
        let lines = parse_source(src, ts_lang());
        assert_eq!(lines.len(), 4);
    }

    #[test]
    fn single_line_source() {
        let src = "const x = 1;";
        let lines = parse_source(src, ts_lang());
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "const x = 1;");
    }

    #[test]
    fn token_text_concatenates_to_line() {
        let src = "const greeting: string = \"hello world\";\nfunction add(a: number, b: number): number { return a + b; }";
        let lines = parse_source(src, ts_lang());
        for line in &lines {
            let concat: String = line.tokens.iter().map(|t| t.text.as_str()).collect();
            assert_eq!(concat, line.text, "tokens must concat to line for: {:?}", line.text);
        }
    }

    #[test]
    fn keywords_classified() {
        let src = "const x = 1;";
        let lines = parse_source(src, ts_lang());
        assert!(lines[0].tokens.iter().any(|t| t.token_type == TokenType::Keyword), "should find keyword");
    }

    #[test]
    fn strings_classified() {
        let src = "const s = \"hello\";";
        let lines = parse_source(src, ts_lang());
        assert!(lines[0].tokens.iter().any(|t| t.token_type == TokenType::String), "should find string");
    }

    #[test]
    fn functions_classified() {
        let src = "function hello() { return 1; }";
        let lines = parse_source(src, ts_lang());
        assert!(lines[0].tokens.iter().any(|t| t.token_type == TokenType::Function), "should find function");
    }

    #[test]
    fn types_classified() {
        let src = "const x: number = 1;";
        let lines = parse_source(src, ts_lang());
        assert!(lines[0].tokens.iter().any(|t| t.token_type == TokenType::Type), "should find type");
    }

    #[test]
    fn comments_classified() {
        let src = "// this is a comment\nconst x = 1;";
        let lines = parse_source(src, ts_lang());
        assert!(lines[0].tokens.iter().any(|t| t.token_type == TokenType::Comment), "should find comment");
    }

    #[test]
    fn empty_lines() {
        let src = "const x = 1;\n\nconst y = 2;";
        let lines = parse_source(src, ts_lang());
        assert_eq!(lines[1].text, "");
        assert!(lines[1].tokens.is_empty());
    }

    #[test]
    fn selective_strips_unneeded() {
        let src = "const a = 1;\nconst b = 2;\nconst c = 3;";
        let needed = vec![false, true, false];
        let lines = parse_source_selective(src, ts_lang(), &needed);
        assert_eq!(lines[0].tokens.len(), 1);
        assert_eq!(lines[0].tokens[0].token_type, TokenType::Plain);
        assert!(lines[1].tokens.len() > 1);
    }

    #[test]
    fn multiline_comment() {
        let src = "/* line one\nline two */\nconst x = 1;";
        let lines = parse_source(src, ts_lang());
        assert!(lines[0].tokens.iter().any(|t| t.token_type == TokenType::Comment));
        assert!(lines[1].tokens.iter().any(|t| t.token_type == TokenType::Comment));
    }

    #[test]
    fn numbers_classified() {
        let src = "const x = 42;";
        let lines = parse_source(src, ts_lang());
        assert!(
            lines[0].tokens.iter().any(|t| t.token_type == TokenType::Number),
            "should find Number token, got: {:?}", lines[0].tokens
        );
    }

    #[test]
    fn operators_classified() {
        let src = "const x = a + b;";
        let lines = parse_source(src, ts_lang());
        assert!(
            lines[0].tokens.iter().any(|t| t.token_type == TokenType::Operator),
            "should find Operator token, got: {:?}", lines[0].tokens
        );
    }

    #[test]
    fn punctuation_classified() {
        let src = "const x = [1, 2];";
        let lines = parse_source(src, ts_lang());
        assert!(
            lines[0].tokens.iter().any(|t| t.token_type == TokenType::Punctuation),
            "should find Punctuation token, got: {:?}", lines[0].tokens
        );
    }

    #[test]
    fn variables_classified() {
        let src = "const foo = bar;";
        let lines = parse_source(src, ts_lang());
        assert!(
            lines[0].tokens.iter().any(|t| t.token_type == TokenType::Variable),
            "should find Variable token, got: {:?}", lines[0].tokens
        );
    }

    #[test]
    fn interface_types_classified() {
        let src = "interface Foo { x: string }";
        let lines = parse_source(src, ts_lang());
        let tokens = &lines[0].tokens;
        assert!(
            tokens.iter().any(|t| t.text == "Foo" && t.token_type == TokenType::Type),
            "should find Type for Foo, got: {:?}", tokens
        );
        assert!(
            tokens.iter().any(|t| t.text == "string" && t.token_type == TokenType::Type),
            "should find Type for string, got: {:?}", tokens
        );
    }

    #[test]
    fn arrow_function_classified() {
        let src = "const f = (x: number) => x + 1;";
        let lines = parse_source(src, ts_lang());
        let tokens = &lines[0].tokens;
        assert!(
            tokens.iter().any(|t| t.text == "f" && (t.token_type == TokenType::Function || t.token_type == TokenType::Variable)),
            "should find Function or Variable for f, got: {:?}", tokens
        );
    }

    #[test]
    fn template_string_classified() {
        let src = "const s = `hello ${name}`;";
        let lines = parse_source(src, ts_lang());
        assert!(
            lines[0].tokens.iter().any(|t| t.token_type == TokenType::String),
            "should find String token, got: {:?}", lines[0].tokens
        );
    }

    #[test]
    fn class_constructor_classified() {
        let src = "class Foo { constructor() {} }";
        let lines = parse_source(src, ts_lang());
        let tokens = &lines[0].tokens;
        assert!(
            tokens.iter().any(|t| t.text == "constructor" && t.token_type == TokenType::Function),
            "should find Function for constructor, got: {:?}", tokens
        );
    }

    #[test]
    fn import_keywords() {
        let src = "import { foo } from 'bar';";
        let lines = parse_source(src, ts_lang());
        let tokens = &lines[0].tokens;
        assert!(
            tokens.iter().any(|t| t.text == "import" && t.token_type == TokenType::Keyword),
            "should find Keyword for import, got: {:?}", tokens
        );
        assert!(
            tokens.iter().any(|t| t.text == "from" && t.token_type == TokenType::Keyword),
            "should find Keyword for from, got: {:?}", tokens
        );
    }

    #[test]
    fn boolean_is_type() {
        let src = "const x: boolean = true;";
        let lines = parse_source(src, ts_lang());
        let tokens = &lines[0].tokens;
        assert!(
            tokens.iter().any(|t| t.text == "boolean" && t.token_type == TokenType::Type),
            "should find Type for boolean, got: {:?}", tokens
        );
        // tree-sitter classifies `true` as constant.builtin → Variable
        assert!(
            tokens.iter().any(|t| t.text == "true" && t.token_type == TokenType::Variable),
            "should find Variable for true, got: {:?}", tokens
        );
    }

    #[test]
    fn async_await_keywords() {
        let src = "async function f() { await p; }";
        let lines = parse_source(src, ts_lang());
        let tokens = &lines[0].tokens;
        assert!(
            tokens.iter().any(|t| t.text == "async" && t.token_type == TokenType::Keyword),
            "should find Keyword for async, got: {:?}", tokens
        );
        assert!(
            tokens.iter().any(|t| t.text == "await" && t.token_type == TokenType::Keyword),
            "should find Keyword for await, got: {:?}", tokens
        );
    }

    #[test]
    fn empty_string_input() {
        let src = r#""""#;
        let lines = parse_source(src, ts_lang());
        assert_eq!(lines.len(), 1, "empty string source should return 1 line");
    }

    #[test]
    fn token_concat_multiline() {
        let src = "const a = 1;\nlet b = 2;\nvar c = 3;\ntype D = string;\nreturn a;";
        let lines = parse_source(src, ts_lang());
        assert_eq!(lines.len(), 5);
        for line in &lines {
            let concat: String = line.tokens.iter().map(|t| t.text.as_str()).collect();
            assert_eq!(concat, line.text, "tokens must concat to line for: {:?}", line.text);
        }
    }

    #[test]
    fn call_expression_function() {
        let src = r#"console.log("hi")"#;
        let lines = parse_source(src, ts_lang());
        let tokens = &lines[0].tokens;
        assert!(
            tokens.iter().any(|t| t.text == "log" && t.token_type == TokenType::Function),
            "should classify log as Function, got: {:?}", tokens
        );
    }
}
