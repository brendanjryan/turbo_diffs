//! Language registry: maps file extensions to tree-sitter parsers.
//!
//! Currently only TypeScript (.ts, .tsx) is supported. The registry returns
//! the appropriate tree-sitter Language and a numeric language ID used in the
//! wire format header.

use tree_sitter::Language;

/// Language IDs used in the wire format header byte.
/// These must stay stable across versions since the client relies on them.
pub const LANG_TYPESCRIPT: u8 = 0;

/// Given a filename extension, return the tree-sitter Language and our wire-format
/// language ID. Returns `None` for unsupported languages.
pub fn language_for_extension(filename: &str) -> Option<(Language, u8)> {
    // Extract the extension from the filename
    let ext = filename.rsplit('.').next().unwrap_or("");
    match ext {
        "ts" => Some((
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            LANG_TYPESCRIPT,
        )),
        "tsx" => Some((
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            LANG_TYPESCRIPT,
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ts_extension_maps_to_typescript() {
        let result = language_for_extension("foo.ts");
        assert!(result.is_some());
        let (_, lang_id) = result.unwrap();
        assert_eq!(lang_id, LANG_TYPESCRIPT);
    }

    #[test]
    fn tsx_extension_maps_to_tsx() {
        let result = language_for_extension("component.tsx");
        assert!(result.is_some());
        let (_, lang_id) = result.unwrap();
        assert_eq!(lang_id, LANG_TYPESCRIPT);
    }

    #[test]
    fn unknown_extension_returns_none() {
        assert!(language_for_extension("main.py").is_none());
        assert!(language_for_extension("lib.rs").is_none());
        assert!(language_for_extension("style.css").is_none());
        assert!(language_for_extension("noextension").is_none());
    }

    #[test]
    fn bare_extension_works() {
        // Edge case: filename is just the extension
        let result = language_for_extension(".ts");
        assert!(result.is_some());
    }

    #[test]
    fn multiple_dots_uses_last_extension() {
        let result = language_for_extension("foo.bar.ts");
        assert!(result.is_some());
        let (_, lang_id) = result.unwrap();
        assert_eq!(lang_id, LANG_TYPESCRIPT);
    }
}
