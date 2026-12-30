//! Find where a name is defined and where it is used.

use crate::git::{Repo, Source};
use crate::syntax::{Kind, Lang, Run, color_lines, junk, lang_for, tags_grammar};
use std::collections::HashMap;
use std::sync::OnceLock;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Language, Parser, Query, QueryCursor};

/// A definition found by the grammar's rules. Lines are 1-based and
/// inclusive; `name_col` is a byte offset in line `name_line`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefHit {
    pub kind: String,
    pub first: u32,
    pub last: u32,
    pub name_line: u32,
    pub name_col: usize,
}

/// A definition ready to show: its text, in colors, capped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefView {
    pub kind: String,
    pub path: String,
    pub first: u32,
    pub last: u32,
    /// At most `MAX_DEF_LINES` lines, and the syntax runs of each.
    pub lines: Vec<String>,
    pub runs: Vec<Vec<Run>>,
    /// Lines of the definition that are not in `lines`.
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseView {
    pub path: String,
    pub line: u32,
    pub text: String,
}

/// What one file does with the name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileRole {
    pub defines: bool,
    pub uses: usize,
}

/// Everything known about a name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    /// Closest to the clicked file first.
    pub defs: Vec<DefView>,
    pub uses: Vec<UseView>,
    /// Uses past the cap, not in `uses`.
    pub more_uses: usize,
    pub by_file: HashMap<String, FileRole>,
}

const MAX_FILES: usize = 200;
const MAX_USES: usize = 2000;
const MAX_DEF_LINES: usize = 60;
const MAX_USE_TEXT: usize = 200;

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// 0 for the clicked file, 1 for its folder, 2 for the rest.
fn path_rank(path: &str, near: &str) -> u8 {
    if path == near {
        0
    } else if dir_of(path) == dir_of(near) {
        1
    } else {
        2
    }
}

fn def_view(lang: Lang, text: &str, lines: &[&str], path: &str, d: &DefHit) -> DefView {
    let total = (d.last - d.first + 1) as usize;
    let shown = total.min(MAX_DEF_LINES);
    let from = (d.first as usize - 1).min(lines.len());
    let to = (from + shown).min(lines.len());
    let colors = color_lines(lang, text, &[(d.first, d.first + shown as u32 - 1)]);
    DefView {
        kind: d.kind.clone(),
        path: path.to_string(),
        first: d.first,
        last: d.last,
        lines: lines[from..to].iter().map(|l| l.to_string()).collect(),
        runs: (from..to)
            .map(|i| {
                colors
                    .as_ref()
                    .and_then(|c| c.get(&(i as u32 + 1)))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect(),
        more: total - (to - from),
    }
}

/// Search the repo for `name`, on the "after" side of `src`. `near` is
/// the file that was clicked: its definitions rank first.
pub fn lookup(repo: &Repo, src: &Source, name: &str, near: &str) -> Symbol {
    let mut sym = Symbol {
        name: name.to_string(),
        ..Symbol::default()
    };
    let mut paths = repo.grep_files(src, name);
    // Past the cap, the files next to the click are the ones that count.
    paths.sort_by(|a, b| (path_rank(a, near), a).cmp(&(path_rank(b, near), b)));
    paths.truncate(MAX_FILES);
    let mut total_uses = 0;
    for path in paths {
        let Some(text) = repo.sides(src, None, Some(&path)).1 else {
            continue;
        };
        let Some(lang) = lang_for(&path, text.lines().next().unwrap_or("")) else {
            continue;
        };
        if junk(&text) {
            continue;
        }
        let defs = definitions(lang, &text, name);
        let mut hits = uses(lang, &text, name, &defs);
        // One use per line, even if the name shows twice on it.
        hits.dedup_by_key(|h| h.0);
        if defs.is_empty() && hits.is_empty() {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for d in &defs {
            sym.defs.push(def_view(lang, &text, &lines, &path, d));
        }
        total_uses += hits.len();
        for (line, _) in &hits {
            if sym.uses.len() >= MAX_USES {
                break;
            }
            let t = lines.get(*line as usize - 1).copied().unwrap_or("").trim();
            sym.uses.push(UseView {
                path: path.clone(),
                line: *line,
                text: t.chars().take(MAX_USE_TEXT).collect(),
            });
        }
        sym.by_file.insert(
            path,
            FileRole {
                defines: !defs.is_empty(),
                uses: hits.len(),
            },
        );
    }
    sym.more_uses = total_uses - sym.uses.len();
    sym.defs.sort_by(|a, b| {
        (path_rank(&a.path, near), &a.path, a.first).cmp(&(
            path_rank(&b.path, near),
            &b.path,
            b.first,
        ))
    });
    sym.uses.sort_by(|a, b| {
        ((a.path != near), &a.path, a.line).cmp(&((b.path != near), &b.path, b.line))
    });
    sym
}

struct Tags {
    language: Language,
    query: Query,
    name: u32,
    /// Capture index to the kind after `definition.`, for definition captures.
    defs: Vec<Option<String>>,
}

/// Each language's definition rules, compiled once.
fn tags(lang: Lang) -> Option<&'static Tags> {
    static CELLS: [OnceLock<Option<Tags>>; 13] = [const { OnceLock::new() }; 13];
    CELLS[lang as usize]
        .get_or_init(|| {
            let (language, src) = tags_grammar(lang)?;
            let query = Query::new(&language, &src).ok()?;
            let names = query.capture_names();
            let name = names.iter().position(|n| *n == "name")? as u32;
            let defs = names
                .iter()
                .map(|n| n.strip_prefix("definition.").map(str::to_string))
                .collect();
            Some(Tags {
                language,
                query,
                name,
                defs,
            })
        })
        .as_ref()
}

/// Every definition of `name` in `source`.
pub fn definitions(lang: Lang, source: &str, name: &str) -> Vec<DefHit> {
    let Some(t) = tags(lang) else {
        return Vec::new();
    };
    if junk(source) {
        return Vec::new();
    }
    let mut parser = Parser::new();
    if parser.set_language(&t.language).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    let mut out: Vec<DefHit> = Vec::new();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&t.query, tree.root_node(), source.as_bytes());
    while let Some(m) = matches.next() {
        let name_node = m
            .captures
            .iter()
            .find(|c| c.index == t.name)
            .map(|c| c.node);
        let def = m
            .captures
            .iter()
            .find_map(|c| t.defs[c.index as usize].as_ref().map(|k| (k, c.node)));
        let (Some(nn), Some((kind, dn))) = (name_node, def) else {
            continue;
        };
        if source.get(nn.byte_range()) != Some(name) {
            continue;
        }
        let hit = DefHit {
            kind: kind.clone(),
            first: dn.start_position().row as u32 + 1,
            last: dn.end_position().row as u32 + 1,
            name_line: nn.start_position().row as u32 + 1,
            name_col: nn.start_position().column,
        };
        // Some grammars report one function twice (C++ with the C rules,
        // Rust methods): keep the first.
        if !out
            .iter()
            .any(|d| (d.first, d.last) == (hit.first, hit.last))
        {
            out.push(hit);
        }
    }
    out.sort_by_key(|d| d.first);
    out
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `(line, byte_col)` of every whole-word use of `name` outside comments
/// and strings, except the names of the definitions in `defs`.
pub fn uses(lang: Lang, source: &str, name: &str, defs: &[DefHit]) -> Vec<(u32, usize)> {
    if name.is_empty() || junk(source) {
        return Vec::new();
    }
    let mut cands: Vec<(u32, usize)> = Vec::new();
    for (i, line) in source.lines().enumerate() {
        let no = i as u32 + 1;
        for (col, _) in line.match_indices(name) {
            let before = line[..col].chars().next_back();
            let after = line[col + name.len()..].chars().next();
            if before.is_some_and(is_word) || after.is_some_and(is_word) {
                continue;
            }
            if defs.iter().any(|d| (d.name_line, d.name_col) == (no, col)) {
                continue;
            }
            cands.push((no, col));
        }
    }
    if cands.is_empty() {
        return cands;
    }
    let mut lines: Vec<u32> = cands.iter().map(|c| c.0).collect();
    lines.dedup();
    let ranges: Vec<(u32, u32)> = lines.iter().map(|l| (*l, *l)).collect();
    let Some(colors) = color_lines(lang, source, &ranges) else {
        return Vec::new();
    };
    cands.retain(|(line, col)| {
        let runs = colors.get(line).map_or(&[][..], |v| v.as_slice());
        clickable(runs, *col, *col + name.len())
    });
    cands
}

/// The byte range of the name that contains character `char_index`:
/// letters, digits and `_`, starting with a letter or `_`, at least 2 long.
pub fn name_at(line: &str, char_index: usize) -> Option<(usize, usize)> {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let (_, c) = *chars.get(char_index)?;
    if !is_word(c) {
        return None;
    }
    let mut lo = char_index;
    while lo > 0 && is_word(chars[lo - 1].1) {
        lo -= 1;
    }
    let mut hi = char_index;
    while hi + 1 < chars.len() && is_word(chars[hi + 1].1) {
        hi += 1;
    }
    let first = chars[lo].1;
    if first.is_ascii_digit() || hi - lo + 1 < 2 {
        return None;
    }
    let start = chars[lo].0;
    let end = chars[hi].0 + chars[hi].1.len_utf8();
    Some((start, end))
}

/// Can the bytes `start..end` of a line be clicked, given its syntax runs?
/// Keywords, comments and strings cannot. (Numbers can: their color also
/// covers constants like `MAX_SIZE`; digit-first words are refused by
/// `name_at`.)
pub fn clickable(runs: &[Run], start: usize, end: usize) -> bool {
    !runs.iter().any(|r| {
        matches!(r.kind, Kind::Keyword | Kind::Comment | Kind::String)
            && r.start < end
            && r.end > start
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::Lang::*;

    fn sh(dir: &std::path::Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    fn repo_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Repo) {
        let d = tempfile::tempdir().unwrap();
        sh(d.path(), &["init", "-q", "-b", "main"]);
        for (name, text) in files {
            let p = d.path().join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let r = Repo::discover(d.path()).unwrap();
        (d, r)
    }

    #[test]
    fn lookup_leads_with_the_definition() {
        let (_d, r) = repo_with(&[
            (
                "a.go",
                "package x\n\nfunc add(a int) int {\n\treturn a\n}\n",
            ),
            ("b.go", "package x\n\nfunc main() {\n\tadd(1)\n}\n"),
        ]);
        let s = lookup(&r, &Source::Worktree, "add", "b.go");
        assert_eq!(s.defs.len(), 1, "{s:?}");
        let d = &s.defs[0];
        assert_eq!((d.path.as_str(), d.first, d.last), ("a.go", 3, 5));
        assert_eq!(d.lines, vec!["func add(a int) int {", "\treturn a", "}"]);
        assert_eq!(d.runs.len(), d.lines.len());
        assert!(
            d.runs[0].iter().any(|r| r.kind == Kind::Keyword),
            "func is a keyword"
        );
        assert_eq!(d.more, 0);
        assert_eq!(s.uses.len(), 1);
        assert_eq!((s.uses[0].path.as_str(), s.uses[0].line), ("b.go", 4));
        assert_eq!(s.uses[0].text, "add(1)");
        assert_eq!(
            s.by_file["a.go"],
            FileRole {
                defines: true,
                uses: 0
            }
        );
        assert_eq!(
            s.by_file["b.go"],
            FileRole {
                defines: false,
                uses: 1
            }
        );
    }

    #[test]
    fn closest_files_are_searched_first_when_over_the_cap() {
        let mut files: Vec<(String, String)> = (0..205)
            .map(|i| {
                (
                    format!("a{i:03}.go"),
                    "package x\nfunc f() { target() }\n".to_string(),
                )
            })
            .collect();
        files.push(("z/def.go".into(), "package z\nfunc target() {}\n".into()));
        files.push((
            "z/use.go".into(),
            "package z\nfunc g() { target() }\n".into(),
        ));
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let (_d, r) = repo_with(&refs);
        let s = lookup(&r, &Source::Worktree, "target", "z/use.go");
        assert_eq!(
            s.defs.len(),
            1,
            "the definition next to the click must not be cut off"
        );
        assert_eq!(s.defs[0].path, "z/def.go");
    }

    #[test]
    fn lookup_ranks_the_closest_definition_first() {
        let (_d, r) = repo_with(&[
            ("x/a.go", "package x\nfunc f() {}\n"),
            ("y/a.go", "package y\nfunc f() {}\n"),
            ("y/b.go", "package y\nfunc g() { f() }\n"),
        ]);
        let s = lookup(&r, &Source::Worktree, "f", "y/b.go");
        let paths: Vec<&str> = s.defs.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(paths, ["y/a.go", "x/a.go"]);
        let s = lookup(&r, &Source::Worktree, "f", "y/a.go");
        assert_eq!(s.defs[0].path, "y/a.go", "the clicked file itself first");
    }

    #[test]
    fn huge_or_minified_matches_are_skipped() {
        let big = format!("var a = '{}'; add();\n", "x".repeat(6000));
        let (_d, r) = repo_with(&[("big.js", &big), ("ok.js", "function add() {}\n")]);
        let s = lookup(&r, &Source::Worktree, "add", "ok.js");
        assert_eq!(s.defs.len(), 1, "{s:?}");
        assert!(s.uses.iter().all(|u| u.path != "big.js"), "{s:?}");
        assert!(!s.by_file.contains_key("big.js"));
    }

    #[test]
    fn no_definition_in_the_repo() {
        let (_d, r) = repo_with(&[(
            "main.go",
            "package x\nimport \"strings\"\nfunc main() { strings.TrimSpace(\" a \") }\n",
        )]);
        let s = lookup(&r, &Source::Worktree, "TrimSpace", "main.go");
        assert!(s.defs.is_empty(), "{s:?}");
        assert_eq!(s.uses.len(), 1);
    }

    #[test]
    fn a_long_definition_is_capped_at_60_lines() {
        let body: String = (0..99).map(|i| format!("\tx{i} := {i}\n")).collect();
        let src = format!("package x\nfunc big() {{\n{body}}}\n");
        let (_d, r) = repo_with(&[("a.go", &src)]);
        let s = lookup(&r, &Source::Worktree, "big", "a.go");
        let d = &s.defs[0];
        assert_eq!(d.lines.len(), 60);
        assert_eq!(d.more, 101 - 60);
    }

    #[test]
    fn finds_definitions_in_each_language() {
        let cases: [(Lang, &str, u32, u32); 10] = [
            (
                C,
                "int add(int a){return a;}\nint main(){return add(1);}\n",
                1,
                1,
            ),
            (Cpp, "int add(int a){return a;}\n", 1, 1),
            (
                Go,
                "package x\nfunc add(a int) int { return a }\nfunc (s S) m() {}\n",
                2,
                2,
            ),
            (Java, "class A { int add(int a){return a;} }\n", 1, 1),
            (JavaScript, "function add(a){return a}\n", 1, 1),
            (
                TypeScript,
                "function add(a: number): number { return a }\n",
                1,
                1,
            ),
            (Tsx, "function add(a: number) { return a }\n", 1, 1),
            (
                Python,
                "def add(a):\n    return a\nclass B:\n    pass\n",
                1,
                2,
            ),
            (Rust, "fn add(a: i32) -> i32 { a }\nstruct S;\n", 1, 1),
            (
                Lua,
                "function add(a) return a end\nlocal function g() end\n",
                1,
                1,
            ),
        ];
        for (lang, src, first, last) in cases {
            let d = definitions(lang, src, "add");
            assert_eq!(d.len(), 1, "{lang:?}: {d:?}");
            assert_eq!((d[0].first, d[0].last), (first, last), "{lang:?}");
            assert_eq!(d[0].name_line, first, "{lang:?}");
        }
        assert!(definitions(Rust, "fn add() {}\n", "nothing").is_empty());
    }

    #[test]
    fn duplicates_are_merged() {
        assert_eq!(
            definitions(Cpp, "int add(int a){return a;}\n", "add").len(),
            1
        );
        let d = definitions(Rust, "struct S;\nimpl S { fn m(&self) {} }\n", "m");
        assert_eq!(d.len(), 1, "{d:?}");
    }

    #[test]
    fn uses_skip_comments_strings_and_the_definition() {
        let src = "package x\n// add is great\nfunc add(a int) int { return a }\nfunc main() { s := \"add\"; add(1); x.add(2) }\n";
        let defs = definitions(Go, src, "add");
        let u = uses(Go, src, "add", &defs);
        assert_eq!(u.len(), 2, "{u:?}");
        assert!(u.iter().all(|(line, _)| *line == 4), "{u:?}");
        // The columns point at the names, not at the line start.
        let line4 = src.lines().nth(3).unwrap();
        for (_, col) in &u {
            assert_eq!(&line4[*col..*col + 3], "add");
        }
        // A longer name is not a use.
        assert!(uses(Go, "package x\nfunc main() { addx(1) }\n", "add", &[]).is_empty());
    }

    #[test]
    fn name_at_rules() {
        assert_eq!(name_at("x = foo_bar(1)", 5), Some((4, 11)));
        assert_eq!(name_at("x = foo_bar(1)", 4), Some((4, 11)));
        assert_eq!(name_at("x = foo_bar(1)", 0), None, "one character");
        assert_eq!(name_at("a 12abc", 3), None, "starts with a digit");
        assert_eq!(name_at("a  b", 1), None, "a space");
        assert_eq!(name_at("ab", 9), None, "past the end");
        assert_eq!(name_at("é = naïve_x(1)", 5), Some((5, 13)), "multi-byte");
    }

    #[test]
    fn keywords_comments_and_strings_are_not_clickable() {
        let run = |kind| {
            [Run {
                start: 0,
                end: 6,
                kind,
            }]
        };
        for kind in [Kind::Keyword, Kind::Comment, Kind::String] {
            assert!(!clickable(&run(kind), 0, 6), "{kind:?}");
            assert!(!clickable(&run(kind), 2, 4), "{kind:?}");
            assert!(clickable(&run(kind), 7, 10), "{kind:?}");
        }
        for kind in [Kind::Function, Kind::Type, Kind::Number, Kind::Property] {
            assert!(clickable(&run(kind), 0, 6), "{kind:?}");
        }
        assert!(clickable(&[], 0, 5));
    }
}
