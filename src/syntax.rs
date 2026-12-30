//! Syntax colors with tree-sitter: pick a grammar by path, parse the whole
//! file, and color only the lines the diff shows.

use std::collections::HashMap;
use std::sync::OnceLock;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Language, Parser, Query, QueryCursor};

/// Files bigger than this are not colored.
const MAX_BYTES: usize = 20 * 1024 * 1024;
/// A line longer than this means minified or generated code: not colored.
const MAX_LINE: usize = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Keyword,
    String,
    Comment,
    Function,
    Type,
    Number,
    Property,
    Punct,
}

/// A colored piece of one line, as byte offsets inside that line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// 1-based line number to its sorted, non-overlapping runs.
pub type LineColors = HashMap<u32, Vec<Run>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    C,
    Cpp,
    Go,
    Java,
    JavaScript,
    TypeScript,
    Tsx,
    Python,
    Rust,
    Lua,
    Toml,
    Json,
    Bash,
}

const ALL: [Lang; 13] = [
    Lang::C,
    Lang::Cpp,
    Lang::Go,
    Lang::Java,
    Lang::JavaScript,
    Lang::TypeScript,
    Lang::Tsx,
    Lang::Python,
    Lang::Rust,
    Lang::Lua,
    Lang::Toml,
    Lang::Json,
    Lang::Bash,
];

/// The grammar for a file, from its extension or its first line.
pub fn lang_for(path: &str, first_line: &str) -> Option<Lang> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    let by_ext = match ext.as_deref() {
        Some("c" | "h") => Some(Lang::C),
        Some("cc" | "cpp" | "cxx" | "hpp" | "hh") => Some(Lang::Cpp),
        Some("go") => Some(Lang::Go),
        Some("java") => Some(Lang::Java),
        Some("js" | "mjs" | "cjs" | "jsx") => Some(Lang::JavaScript),
        Some("ts" | "mts" | "cts") => Some(Lang::TypeScript),
        Some("tsx") => Some(Lang::Tsx),
        Some("py") => Some(Lang::Python),
        Some("rs") => Some(Lang::Rust),
        Some("lua") => Some(Lang::Lua),
        Some("toml") => Some(Lang::Toml),
        Some("json") => Some(Lang::Json),
        Some("sh" | "bash") => Some(Lang::Bash),
        _ => None,
    };
    by_ext.or_else(|| {
        let l = first_line.trim_end();
        matches!(l, "#!/bin/bash" | "#!/bin/sh" | "#!/usr/bin/env bash").then_some(Lang::Bash)
    })
}

fn grammar(lang: Lang) -> (Language, String) {
    let js = tree_sitter_javascript::HIGHLIGHT_QUERY;
    let ts = tree_sitter_typescript::HIGHLIGHTS_QUERY;
    match lang {
        Lang::C => (
            tree_sitter_c::LANGUAGE.into(),
            tree_sitter_c::HIGHLIGHT_QUERY.into(),
        ),
        Lang::Cpp => (
            tree_sitter_cpp::LANGUAGE.into(),
            format!(
                "{}\n{}",
                tree_sitter_cpp::HIGHLIGHT_QUERY,
                tree_sitter_c::HIGHLIGHT_QUERY
            ),
        ),
        Lang::Go => (
            tree_sitter_go::LANGUAGE.into(),
            tree_sitter_go::HIGHLIGHTS_QUERY.into(),
        ),
        Lang::Java => (
            tree_sitter_java::LANGUAGE.into(),
            tree_sitter_java::HIGHLIGHTS_QUERY.into(),
        ),
        Lang::JavaScript => (
            tree_sitter_javascript::LANGUAGE.into(),
            format!("{}\n{}", tree_sitter_javascript::JSX_HIGHLIGHT_QUERY, js),
        ),
        Lang::TypeScript => (
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            format!("{ts}\n{js}"),
        ),
        Lang::Tsx => (
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            format!(
                "{ts}\n{}\n{js}",
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY
            ),
        ),
        Lang::Python => (
            tree_sitter_python::LANGUAGE.into(),
            tree_sitter_python::HIGHLIGHTS_QUERY.into(),
        ),
        Lang::Rust => (
            tree_sitter_rust::LANGUAGE.into(),
            tree_sitter_rust::HIGHLIGHTS_QUERY.into(),
        ),
        Lang::Lua => (
            tree_sitter_lua::LANGUAGE.into(),
            tree_sitter_lua::HIGHLIGHTS_QUERY.into(),
        ),
        Lang::Toml => (
            tree_sitter_toml_ng::LANGUAGE.into(),
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY.into(),
        ),
        Lang::Json => (
            tree_sitter_json::LANGUAGE.into(),
            tree_sitter_json::HIGHLIGHTS_QUERY.into(),
        ),
        Lang::Bash => (
            tree_sitter_bash::LANGUAGE.into(),
            tree_sitter_bash::HIGHLIGHT_QUERY.into(),
        ),
    }
}

/// The tree-sitter language and the grammar's definition rules, for
/// languages that have them (not Bash, TOML or JSON). C++ adds the C rules;
/// TypeScript and TSX add the JavaScript rules.
pub fn tags_grammar(lang: Lang) -> Option<(Language, String)> {
    let js = tree_sitter_javascript::TAGS_QUERY;
    let src = match lang {
        Lang::C => tree_sitter_c::TAGS_QUERY.to_string(),
        Lang::Cpp => format!(
            "{}\n{}",
            tree_sitter_cpp::TAGS_QUERY,
            tree_sitter_c::TAGS_QUERY
        ),
        Lang::Go => tree_sitter_go::TAGS_QUERY.to_string(),
        Lang::Java => tree_sitter_java::TAGS_QUERY.to_string(),
        Lang::JavaScript => js.to_string(),
        Lang::TypeScript | Lang::Tsx => format!("{}\n{js}", tree_sitter_typescript::TAGS_QUERY),
        Lang::Python => tree_sitter_python::TAGS_QUERY.to_string(),
        Lang::Rust => tree_sitter_rust::TAGS_QUERY.to_string(),
        Lang::Lua => tree_sitter_lua::TAGS_QUERY.to_string(),
        Lang::Toml | Lang::Json | Lang::Bash => return None,
    };
    Some((grammar(lang).0, src))
}

struct Compiled {
    language: Language,
    query: Query,
    /// Capture index to the color it paints, if any.
    kinds: Vec<Option<Kind>>,
}

fn kind_of(capture: &str) -> Option<Kind> {
    let head = capture.split('.').next().unwrap_or(capture);
    Some(match head {
        "keyword" | "conditional" | "repeat" | "include" => Kind::Keyword,
        "string" | "character" | "escape" => Kind::String,
        "comment" => Kind::Comment,
        "function" | "method" => Kind::Function,
        "type" | "constructor" | "tag" => Kind::Type,
        "number" | "boolean" | "constant" => Kind::Number,
        "property" | "field" => Kind::Property,
        "operator" | "punctuation" => Kind::Punct,
        _ => return None,
    })
}

/// The grammar and its query, built once per language. `None` if the
/// query does not compile (a test makes sure that never ships).
fn compiled(lang: Lang) -> Option<&'static Compiled> {
    static CELLS: [OnceLock<Option<Compiled>>; 13] = [const { OnceLock::new() }; 13];
    let i = ALL.iter().position(|l| *l == lang)?;
    CELLS[i]
        .get_or_init(|| {
            let (language, src) = grammar(lang);
            let query = Query::new(&language, &src).ok()?;
            let kinds = query.capture_names().iter().map(|n| kind_of(n)).collect();
            Some(Compiled {
                language,
                query,
                kinds,
            })
        })
        .as_ref()
}

/// Is this source minified, generated or too big to color?
pub(crate) fn junk(source: &str) -> bool {
    source.len() > MAX_BYTES || source.lines().any(|l| l.len() > MAX_LINE)
}

/// Parse all of `source`, then color only the inclusive 1-based line
/// ranges in `lines`. `None` for junk, an unknown query, or a failed parse.
pub fn color_lines(lang: Lang, source: &str, lines: &[(u32, u32)]) -> Option<LineColors> {
    if junk(source) {
        return None;
    }
    let c = compiled(lang)?;
    let mut parser = Parser::new();
    parser.set_language(&c.language).ok()?;
    let tree = parser.parse(source, None)?;

    // Byte offset where each line starts (0-based line index).
    let mut starts = vec![0usize];
    starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
    let line_end = |idx: usize| -> usize {
        starts
            .get(idx + 1)
            .map_or(source.len(), |s| s.saturating_sub(1))
    };

    let mut out = LineColors::new();
    for &(first, last) in lines {
        if first == 0 || first > last || first as usize > starts.len() {
            continue;
        }
        let first_i = first as usize - 1;
        let last_i = (last as usize - 1).min(starts.len() - 1);
        let lo = starts[first_i];
        let hi = line_end(last_i);
        if hi <= lo {
            continue;
        }

        // Collect captures that touch the range.
        let mut caps: Vec<(usize, usize, usize, Kind)> = Vec::new();
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(lo..hi);
        let mut it = cursor.captures(&c.query, tree.root_node(), source.as_bytes());
        while let Some((m, ci)) = it.next() {
            let cap = m.captures[*ci];
            if let Some(kind) = c.kinds[cap.index as usize] {
                let (s, e) = (cap.node.start_byte(), cap.node.end_byte());
                if e > lo && s < hi {
                    caps.push((s, e, m.pattern_index, kind));
                }
            }
        }
        // Outer and later patterns first, so inner nodes and earlier
        // patterns paint last and win.
        caps.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then((b.1 - b.0).cmp(&(a.1 - a.0)))
                .then(b.2.cmp(&a.2))
        });
        let mut paint: Vec<Option<Kind>> = vec![None; hi - lo];
        for (s, e, _, kind) in caps {
            for p in &mut paint[s.max(lo) - lo..e.min(hi) - lo] {
                *p = Some(kind);
            }
        }

        for (li, &ls) in starts.iter().enumerate().take(last_i + 1).skip(first_i) {
            let le = line_end(li);
            let mut runs: Vec<Run> = Vec::new();
            for b in ls..le {
                let Some(kind) = paint[b - lo] else { continue };
                match runs.last_mut() {
                    Some(r) if r.end == b - ls && r.kind == kind => r.end += 1,
                    _ => runs.push(Run {
                        start: b - ls,
                        end: b - ls + 1,
                        kind,
                    }),
                }
            }
            if !runs.is_empty() {
                out.insert(li as u32 + 1, runs);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of<'a>(src: &'a str, line: u32, r: &Run) -> &'a str {
        let l = src.lines().nth(line as usize - 1).unwrap();
        &l[r.start..r.end]
    }

    fn find(src: &str, c: &LineColors, line: u32, want: &str) -> Option<Kind> {
        c.get(&line)?
            .iter()
            .find(|r| text_of(src, line, r) == want)
            .map(|r| r.kind)
    }

    #[test]
    fn every_language_query_compiles() {
        for l in ALL {
            assert!(compiled(l).is_some(), "{l:?} query does not compile");
        }
    }

    #[test]
    fn lang_by_extension_and_shebang() {
        assert_eq!(lang_for("a/b.rs", ""), Some(Lang::Rust));
        assert_eq!(lang_for("x.tsx", ""), Some(Lang::Tsx));
        assert_eq!(lang_for("x.h", ""), Some(Lang::C));
        assert_eq!(lang_for("run", "#!/bin/bash"), Some(Lang::Bash));
        assert_eq!(lang_for("notes.txt", ""), None);
        assert_eq!(lang_for("Makefile", ""), None);
    }

    #[test]
    fn rust_basics() {
        let src = "fn main() {\n    let s = \"hi\"; // c\n}\n";
        let c = color_lines(Lang::Rust, src, &[(1, 3)]).unwrap();
        assert_eq!(find(src, &c, 1, "fn"), Some(Kind::Keyword));
        assert_eq!(find(src, &c, 1, "main"), Some(Kind::Function));
        assert_eq!(find(src, &c, 2, "\"hi\""), Some(Kind::String));
        assert_eq!(find(src, &c, 2, "// c"), Some(Kind::Comment));
    }

    #[test]
    fn comment_that_starts_above_the_range() {
        let src = "/* one\ntwo\nthree */\nint x;\n";
        let c = color_lines(Lang::C, src, &[(2, 2)]).unwrap();
        assert_eq!(
            c.get(&2),
            Some(&vec![Run {
                start: 0,
                end: 3,
                kind: Kind::Comment
            }])
        );
        assert!(!c.contains_key(&1));
    }

    #[test]
    fn junk_is_skipped() {
        let src = format!("var a = '{}';\n", "x".repeat(5_001));
        assert!(color_lines(Lang::JavaScript, &src, &[(1, 1)]).is_none());
    }

    #[test]
    fn ranges_past_the_end_do_not_panic() {
        let src = "x = 1\n";
        let c = color_lines(Lang::Python, src, &[(1, 50), (40, 60), (0, 0)]).unwrap();
        assert!(c.keys().all(|k| *k == 1));
    }
}
