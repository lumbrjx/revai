//! Notes files written by the agent: parse, check, load, and match to blocks.

use crate::git::{Source, valid_rev};
use crate::unidiff::FileDiff;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Notes files bigger than this are refused.
const MAX_BYTES: u64 = 5_000_000;
/// How far (in lines) from `line` the anchor text may sit.
const ANCHOR_DRIFT: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Notes {
    pub id: String,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub title: String,
    pub source: Source,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub blocks: Vec<BlockNote>,
    /// An agent may write this as a list of `{ "word", "meaning" }` or as an object of
    /// `"word": "meaning"`. Both are read. It never stops the notes from opening.
    #[serde(default, deserialize_with = "lenient_words")]
    pub words: Vec<Word>,
    /// The change told in order, for Play. Optional.
    #[serde(default)]
    pub story: Vec<StoryStep>,
    /// Which step affects which, for the story map. `None` when the notes have no list of
    /// links (the map then shows the steps in story order); `Some` of an empty list when
    /// the agent says there are none. A malformed link is left out, it never stops the notes
    /// from opening.
    #[serde(default, deserialize_with = "lenient_links")]
    pub links: Option<Vec<Link>>,
}

/// A link of the story: step `from` affects step `to`. Step numbers count
/// from 1, as the Play card shows them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Link {
    pub from: u32,
    pub to: u32,
    #[serde(default)]
    pub why: String,
}

/// `words`: a list of `{ "word", "meaning" }`, or an object of `"word": "meaning"`, in the order
/// written. A broken entry is left out and any other type means no words.
fn lenient_words<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Word>, D::Error> {
    use serde::de::{MapAccess, SeqAccess, Visitor};
    use serde_json::Value;
    struct Words;
    impl<'de> Visitor<'de> for Words {
        type Value = Vec<Word>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a list or an object of words")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<Word>, A::Error> {
            let mut out = Vec::new();
            while let Some(v) = seq.next_element::<Value>()? {
                if let Ok(w) = serde_json::from_value::<Word>(v) {
                    out.push(w);
                }
            }
            Ok(out)
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Vec<Word>, A::Error> {
            let mut out = Vec::new();
            while let Some((word, v)) = map.next_entry::<String, Value>()? {
                if let Value::String(meaning) = v {
                    out.push(Word { word, meaning });
                }
            }
            Ok(out)
        }
        fn visit_str<E>(self, _: &str) -> Result<Vec<Word>, E> {
            Ok(Vec::new())
        }
        fn visit_bool<E>(self, _: bool) -> Result<Vec<Word>, E> {
            Ok(Vec::new())
        }
        fn visit_i64<E>(self, _: i64) -> Result<Vec<Word>, E> {
            Ok(Vec::new())
        }
        fn visit_u64<E>(self, _: u64) -> Result<Vec<Word>, E> {
            Ok(Vec::new())
        }
        fn visit_f64<E>(self, _: f64) -> Result<Vec<Word>, E> {
            Ok(Vec::new())
        }
        fn visit_unit<E>(self) -> Result<Vec<Word>, E> {
            Ok(Vec::new())
        }
    }
    d.deserialize_any(Words)
}

/// `see`: one text, or a list of texts. Anything that is not text is left out.
fn lenient_see<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    use serde_json::Value;
    Ok(match Value::deserialize(d)? {
        Value::String(s) => vec![s],
        Value::Array(items) => items
            .into_iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    })
}

fn lenient_links<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<Link>>, D::Error> {
    let raw = serde_json::Value::deserialize(d)?;
    let serde_json::Value::Array(items) = raw else {
        return Ok(None);
    };
    Ok(Some(
        items
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
    ))
}

/// One step of the story: where we go, and why.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StoryStep {
    pub file: String,
    /// First and last line in the new file, inclusive.
    pub lines: [u32; 2],
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub what: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BlockNote {
    pub file: String,
    pub line: u32,
    #[serde(default)]
    pub anchor: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub what: Option<String>,
    /// One text or a list of texts. It never stops the notes from opening.
    #[serde(default, deserialize_with = "lenient_see")]
    pub see: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Word {
    pub word: String,
    pub meaning: String,
}

#[derive(Debug, thiserror::Error)]
pub enum NotesError {
    #[error("no notes found: {0}")]
    NotFound(String),
    #[error("invalid notes file: {0}")]
    Invalid(String),
    #[error("could not read notes: {0}")]
    Io(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesSummary {
    pub id: String,
    pub created: String,
    pub title: String,
}

/// 3 to 16 chars of a-z and 0-9. `ls` is reserved for the command.
pub fn valid_id(s: &str) -> bool {
    (3..=16).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && s != "ls"
}

/// Remove terminal control sequences and characters that hide text.
/// Newlines and tabs become spaces.
pub fn sanitize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\n' | '\t' | '\r' => out.push(' '),
            '\u{1b}' => match it.peek().copied() {
                Some('[') => {
                    it.next();
                    // CSI: parameters, then one final byte 0x40 to 0x7e.
                    for n in it.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    it.next();
                    // OSC: ends at BEL or ESC \.
                    while let Some(n) = it.next() {
                        if n == '\u{7}' {
                            break;
                        }
                        if n == '\u{1b}' {
                            it.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    it.next();
                }
                None => {}
            },
            c if c.is_control() => {}
            '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{061c}' => {}
            c => out.push(c),
        }
    }
    out
}

fn valid_file(f: &str) -> bool {
    !f.is_empty()
        && !f.starts_with(['/', '\\'])
        && !f.chars().any(char::is_control)
        && !f.split(['/', '\\']).any(|p| p == "..")
}

fn bad(msg: impl Into<String>) -> NotesError {
    NotesError::Invalid(msg.into())
}

fn clean_opt(o: &mut Option<String>) {
    if let Some(s) = o {
        *s = sanitize(s);
    }
}

/// What a JSON value is, for a message.
fn json_kind(v: &serde_json::Value) -> &'static str {
    use serde_json::Value;
    match v {
        Value::Null => "nothing (null)",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

pub fn parse(json: &str) -> Result<Notes, NotesError> {
    // The two lists that must be lists: say which key is wrong, not just a line and a column.
    let raw: serde_json::Value = serde_json::from_str(json).map_err(|e| bad(e.to_string()))?;
    for key in ["blocks", "story"] {
        if let Some(v) = raw.get(key) {
            if !v.is_array() {
                return Err(bad(format!("\"{key}\" must be a list, found {}", json_kind(v))));
            }
        }
    }
    let mut n: Notes = serde_json::from_str(json).map_err(|e| bad(e.to_string()))?;
    if !valid_id(&n.id) {
        return Err(bad(format!(
            "bad id {:?} (use 3 to 16 of a-z, 0-9; not \"ls\")",
            n.id
        )));
    }
    match &n.source {
        Source::Commit { rev } if !valid_rev(rev) => return Err(bad(format!("bad rev {rev:?}"))),
        Source::Range { from, to } => {
            for r in [from, to] {
                if !valid_rev(r) {
                    return Err(bad(format!("bad rev {r:?}")));
                }
            }
        }
        _ => {}
    }
    for b in &mut n.blocks {
        if !valid_file(&b.file) {
            return Err(bad(format!("bad file path {:?}", b.file)));
        }
        b.anchor = sanitize(&b.anchor);
        clean_opt(&mut b.reason);
        clean_opt(&mut b.what);
        b.see.iter_mut().for_each(|s| *s = sanitize(s));
    }
    for st in &mut n.story {
        if !valid_file(&st.file) {
            return Err(bad(format!("bad story file path {:?}", st.file)));
        }
        let [a, b] = st.lines;
        if a == 0 || a > b {
            return Err(bad(format!("bad story lines [{a}, {b}] in {}", st.file)));
        }
        st.why = sanitize(&st.why);
        clean_opt(&mut st.what);
    }
    for l in n.links.iter_mut().flatten() {
        l.why = sanitize(&l.why);
    }
    n.created = sanitize(&n.created);
    n.title = sanitize(&n.title);
    n.why = sanitize(&n.why);
    for w in &mut n.words {
        w.word = sanitize(&w.word);
        w.meaning = sanitize(&w.meaning);
    }
    Ok(n)
}

pub fn notes_dir(root: &Path) -> PathBuf {
    root.join(".revai").join("notes")
}

fn read_file(path: &Path) -> Result<String, NotesError> {
    let meta = std::fs::metadata(path).map_err(|e| NotesError::Io(e.to_string()))?;
    if meta.len() > MAX_BYTES {
        return Err(bad("file is too large"));
    }
    std::fs::read_to_string(path).map_err(|e| NotesError::Io(e.to_string()))
}

pub fn load(root: &Path, id: &str) -> Result<Notes, NotesError> {
    if !valid_id(id) {
        return Err(bad(format!("bad id {id:?}")));
    }
    let path = notes_dir(root).join(format!("{id}.json"));
    if !path.is_file() {
        return Err(NotesError::NotFound(id.to_string()));
    }
    let n = parse(&read_file(&path)?)?;
    if n.id != id {
        return Err(bad(format!(
            "file name says {id} but the id inside is {}",
            n.id
        )));
    }
    Ok(n)
}

/// Valid notes in the repo, newest first. Invalid files are skipped.
fn all(root: &Path) -> Vec<Notes> {
    let Ok(dir) = std::fs::read_dir(notes_dir(root)) else {
        return Vec::new();
    };
    let mut v: Vec<Notes> = dir
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| {
            let stem = p.file_stem()?.to_str()?.to_string();
            load(root, &stem).ok()
        })
        .collect();
    v.sort_by(|a, b| (&b.created, &b.id).cmp(&(&a.created, &a.id)));
    v
}

/// One line per notes file that could not be loaded, for a warning.
pub fn problems(root: &Path) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(notes_dir(root)) else {
        return Vec::new();
    };
    let mut v: Vec<String> = dir
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| {
            let stem = p.file_stem()?.to_str()?.to_string();
            load(root, &stem).err().map(|e| format!("{stem}.json: {e}"))
        })
        .collect();
    v.sort();
    v
}

pub fn latest(root: &Path) -> Result<Notes, NotesError> {
    all(root)
        .into_iter()
        .next()
        .ok_or_else(|| NotesError::NotFound("no notes in this repo yet".into()))
}

pub fn list(root: &Path) -> Vec<NotesSummary> {
    all(root)
        .into_iter()
        .map(|n| NotesSummary {
            id: n.id,
            created: n.created,
            title: n.title,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    pub note: BlockNote,
    pub stale: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attachment {
    /// Keyed by (file index, block index).
    pub by_block: HashMap<(usize, usize), Attached>,
    /// Notes that match no block, or a block that already has a note.
    pub orphans: Vec<BlockNote>,
}

pub fn attach(notes: &Notes, files: &[FileDiff]) -> Attachment {
    let mut out = Attachment::default();
    for note in &notes.blocks {
        let found = files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.path() == note.file)
            .find_map(|(fi, f)| {
                f.blocks
                    .iter()
                    .position(|b| b.lines.iter().any(|l| l.new_no == Some(note.line)))
                    .map(|bi| (fi, bi))
            });
        let Some((fi, bi)) = found else {
            out.orphans.push(note.clone());
            continue;
        };
        if out.by_block.contains_key(&(fi, bi)) {
            out.orphans.push(note.clone());
            continue;
        }
        let anchor = note.anchor.trim();
        let stale = !anchor.is_empty()
            && !files[fi].blocks[bi].lines.iter().any(|l| {
                l.new_no
                    .is_some_and(|n| n.abs_diff(note.line) <= ANCHOR_DRIFT)
                    && l.text.trim() == anchor
            });
        out.by_block.insert(
            (fi, bi),
            Attached {
                note: note.clone(),
                stale,
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Source;
    use crate::unidiff::parse as parse_diff;
    use std::fs;

    const GOOD: &str = r#"{
  "id": "a3f9",
  "created": "2026-12-14T10:40:00Z",
  "title": "chunked uploads",
  "source": { "kind": "worktree" },
  "why": "lets users upload files in chunks",
  "blocks": [
    {
      "file": "src/buf.c",
      "line": 40,
      "anchor": "if (n > cap) return -1;",
      "reason": "copy could overflow, so a size check was added",
      "what": "returns an error when the copy is bigger than the buffer",
      "see": ["src/upload.c:12"]
    }
  ],
  "words": [{ "word": "overflow", "meaning": "writing past the end of a buffer" }]
}"#;

    const DIFF: &str = "\
diff --git a/src/buf.c b/src/buf.c
--- a/src/buf.c
+++ b/src/buf.c
@@ -38,3 +38,4 @@
 size_t cap = buf->cap;
-int max = 10;
+int max = 20;
+if (n > cap) return -1;
 memcpy(dst, src, n);
";

    fn with(edit: impl Fn(&mut serde_json::Value)) -> String {
        let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
        edit(&mut v);
        v.to_string()
    }

    fn invalid(json: &str) -> bool {
        matches!(parse(json), Err(NotesError::Invalid(_)))
    }

    const WORDS_LIST: &str =
        r#""words": [{ "word": "overflow", "meaning": "writing past the end of a buffer" }]"#;

    fn with_words(words: &str) -> String {
        assert!(GOOD.contains(WORDS_LIST));
        GOOD.replace(WORDS_LIST, &format!("\"words\": {words}"))
    }

    fn pairs(n: &Notes) -> Vec<(&str, &str)> {
        n.words.iter().map(|w| (w.word.as_str(), w.meaning.as_str())).collect()
    }

    #[test]
    fn words_written_as_an_object_are_read_in_the_order_written() {
        let n = parse(&with_words(r#"{ "Zed": "the last letter", "Aura": "an agent" }"#)).unwrap();
        assert_eq!(pairs(&n), [("Zed", "the last letter"), ("Aura", "an agent")]);
    }

    #[test]
    fn words_as_an_object_skip_entries_that_are_not_text() {
        let n = parse(&with_words(r#"{ "a": "one", "b": 5, "c": ["x"], "d": "four" }"#)).unwrap();
        assert_eq!(pairs(&n), [("a", "one"), ("d", "four")]);
    }

    #[test]
    fn words_as_a_list_skip_the_broken_entries() {
        let n = parse(&with_words(
            r#"[{ "word": "a", "meaning": "b" }, { "word": "no meaning" }, 5, "x"]"#,
        ))
        .unwrap();
        assert_eq!(pairs(&n), [("a", "b")]);
    }

    #[test]
    fn words_of_any_other_type_mean_no_words() {
        for words in ["\"text\"", "5", "true", "null"] {
            let n = parse(&with_words(words)).unwrap_or_else(|e| panic!("{words}: {e}"));
            assert!(n.words.is_empty(), "{words}");
        }
    }

    #[test]
    fn words_from_an_object_are_cleaned_like_the_others() {
        let n = parse(&with_words(r#"{ "a\u001b[31mb": "x\ny" }"#)).unwrap();
        assert!(n.words[0].word.chars().all(|c| !c.is_control()), "{:?}", n.words[0]);
        assert!(!n.words[0].meaning.contains('\n'));
    }

    #[test]
    fn see_written_as_one_text_is_read() {
        let n = parse(&with(|v| v["blocks"][0]["see"] = serde_json::json!("src/upload.c:12"))).unwrap();
        assert_eq!(n.blocks[0].see, ["src/upload.c:12"]);
    }

    #[test]
    fn see_skips_what_is_not_text() {
        let n = parse(&with(|v| v["blocks"][0]["see"] = serde_json::json!(["a:1", 5, null, "b:2"]))).unwrap();
        assert_eq!(n.blocks[0].see, ["a:1", "b:2"]);
        let n = parse(&with(|v| v["blocks"][0]["see"] = serde_json::json!({ "a": 1 }))).unwrap();
        assert!(n.blocks[0].see.is_empty());
    }

    #[test]
    fn a_list_written_as_an_object_names_the_key() {
        for key in ["blocks", "story"] {
            let json = with(|v| v[key] = serde_json::json!({ "a": 1 }));
            match parse(&json) {
                Err(NotesError::Invalid(m)) => {
                    assert!(m.contains(&format!("\"{key}\"")), "{m}");
                    assert!(m.contains("list") && m.contains("object"), "{m}");
                }
                other => panic!("{key}: {other:?}"),
            }
        }
    }

    #[test]
    fn good_notes_parse() {
        let n = parse(GOOD).unwrap();
        assert_eq!(n.id, "a3f9");
        assert_eq!(n.blocks.len(), 1);
        assert_eq!(n.source, Source::Worktree);
        assert_eq!(n.words.len(), 1);
        assert_eq!(n.blocks[0].see, ["src/upload.c:12"]);
        assert!(n.story.is_empty());
    }

    fn with_story(story: &str) -> String {
        GOOD.replacen(
            "\"blocks\":",
            &format!("\"story\": {story},\n  \"blocks\":"),
            1,
        )
    }

    #[test]
    fn story_parses() {
        let n = parse(&with_story(
            r#"[{"file":"src/a.rs","lines":[3,9],"why":"first\u001b[2J","what":"adds x"}]"#,
        ))
        .unwrap();
        assert_eq!(n.story.len(), 1);
        assert_eq!(n.story[0].lines, [3, 9]);
        assert_eq!(n.story[0].why, "first");
        assert_eq!(n.story[0].what.as_deref(), Some("adds x"));
    }

    fn with_links(links: &str) -> String {
        GOOD.replacen(
            "\"blocks\":",
            &format!("\"links\": {links},\n  \"blocks\":"),
            1,
        )
    }

    #[test]
    fn links_parse() {
        let n = parse(&with_links(
            r#"[{"from":1,"to":2,"why":"calls it\u001b[2J"},{"from":2,"to":3}]"#,
        ))
        .unwrap();
        let links = n.links.as_deref().unwrap();
        assert_eq!(links.len(), 2);
        assert_eq!((links[0].from, links[0].to), (1, 2));
        assert_eq!(links[0].why, "calls it");
        assert_eq!(links[1].why, "");
    }

    #[test]
    fn no_links_key_is_none_and_an_empty_list_is_some() {
        assert!(parse(GOOD).unwrap().links.is_none());
        assert_eq!(parse(&with_links("[]")).unwrap().links, Some(Vec::new()));
        assert!(parse(&with_links("null")).unwrap().links.is_none());
        assert!(parse(&with_links("\"x\"")).unwrap().links.is_none());
    }

    #[test]
    fn bad_link_numbers_do_not_refuse_the_notes() {
        let n = parse(&with_links(r#"[{"from":0,"to":99,"why":"w"}]"#)).unwrap();
        assert_eq!(n.links.unwrap().len(), 1);
    }

    #[test]
    fn malformed_links_are_skipped() {
        let n = parse(&with_links(
            r#"[{"from":"a","to":2},{"from":1,"to":2,"why":"ok"},5,{"from":-1,"to":2},{"to":2}]"#,
        ))
        .unwrap();
        let links = n.links.unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].why, "ok");
    }

    #[test]
    fn story_bad_path_or_lines_refused() {
        for s in [
            r#"[{"file":"../x","lines":[1,2],"why":"w"}]"#,
            r#"[{"file":"a.rs","lines":[0,2],"why":"w"}]"#,
            r#"[{"file":"a.rs","lines":[5,2],"why":"w"}]"#,
            r#"[{"file":"a.rs","lines":[5],"why":"w"}]"#,
        ] {
            assert!(invalid(&with_story(s)), "{s}");
        }
    }

    #[test]
    fn optional_fields_may_be_missing() {
        let j = with(|v| v["blocks"] = serde_json::json!([{ "file": "a.c", "line": 1 }]));
        let n = parse(&j).unwrap();
        assert_eq!(n.blocks[0].reason, None);
        assert_eq!(n.blocks[0].what, None);
        assert!(n.blocks[0].see.is_empty());
    }

    #[test]
    fn bad_id_is_refused() {
        for id in ["LS!", "ls", "../x", "", "abcdefghijklmnopq"] {
            assert!(invalid(&with(|v| v["id"] = id.into())), "{id:?}");
        }
    }

    #[test]
    fn unsafe_source_is_refused() {
        assert!(invalid(&with(
            |v| v["source"] = serde_json::json!({"kind":"commit","rev":"-p"})
        )));
        assert!(invalid(&with(
            |v| v["source"] = serde_json::json!({"kind":"range","from":"a..b","to":"main"})
        )));
    }

    #[test]
    fn unsafe_paths_are_refused() {
        for f in ["../etc/passwd", "/etc/passwd", "a/../../b", "a\\..\\b"] {
            let j = with(|v| v["blocks"][0]["file"] = f.into());
            assert!(invalid(&j), "{f}");
        }
    }

    #[test]
    fn control_characters_are_stripped() {
        let j = with(|v| {
            v["blocks"][0]["reason"] = "ok\u{1b}[2Jdone\u{202e}evil".into();
            v["why"] = "a\nb".into();
        });
        let n = parse(&j).unwrap();
        assert_eq!(n.blocks[0].reason.as_deref(), Some("okdoneevil"));
        assert_eq!(n.why, "a b");
    }

    #[test]
    fn invalid_json_names_the_problem() {
        match parse("{") {
            Err(NotesError::Invalid(m)) => assert!(!m.is_empty()),
            other => panic!("{other:?}"),
        }
    }

    fn put(root: &std::path::Path, id: &str, created: &str, file_id: &str) {
        let dir = notes_dir(root);
        fs::create_dir_all(&dir).unwrap();
        let j = with(|v| {
            v["id"] = id.into();
            v["created"] = created.into();
        });
        fs::write(dir.join(format!("{file_id}.json")), j).unwrap();
    }

    #[test]
    fn load_latest_and_list() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "old1", "2026-12-01T00:00:00Z", "old1");
        put(d.path(), "new1", "2026-12-14T00:00:00Z", "new1");
        assert_eq!(latest(d.path()).unwrap().id, "new1");
        let ids: Vec<String> = list(d.path()).into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["new1", "old1"]);
        assert!(matches!(
            load(d.path(), "nope"),
            Err(NotesError::NotFound(_))
        ));
        put(d.path(), "real", "2026-12-02T00:00:00Z", "fake");
        assert!(matches!(
            load(d.path(), "fake"),
            Err(NotesError::Invalid(_))
        ));
        assert!(matches!(
            load(d.path(), "../x"),
            Err(NotesError::Invalid(_))
        ));
    }

    #[test]
    fn latest_with_no_notes_is_not_found() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(latest(d.path()), Err(NotesError::NotFound(_))));
        assert!(list(d.path()).is_empty());
    }

    #[test]
    fn attach_finds_block_and_flags_stale() {
        let files = parse_diff(DIFF);
        let n = parse(GOOD).unwrap();
        let a = attach(&n, &files);
        let got = &a.by_block[&(0, 0)];
        assert!(!got.stale);
        assert!(a.orphans.is_empty());

        let stale = with(|v| v["blocks"][0]["anchor"] = "gone".into());
        let a = attach(&parse(&stale).unwrap(), &files);
        assert!(a.by_block[&(0, 0)].stale);

        let far = with(|v| v["blocks"][0]["line"] = 900.into());
        let a = attach(&parse(&far).unwrap(), &files);
        assert!(a.by_block.is_empty());
        assert_eq!(a.orphans.len(), 1);
    }

    #[test]
    fn second_note_on_same_block_goes_to_orphans() {
        let files = parse_diff(DIFF);
        let two = with(|v| {
            let b = v["blocks"][0].clone();
            v["blocks"].as_array_mut().unwrap().push(b);
        });
        let a = attach(&parse(&two).unwrap(), &files);
        assert_eq!(a.by_block.len(), 1);
        assert_eq!(a.orphans.len(), 1);
    }

    #[test]
    fn problems_names_each_broken_file() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "good", "2026-12-02T00:00:00Z", "good");
        let dir = notes_dir(d.path());
        fs::write(dir.join("bad1.json"), "{").unwrap();
        fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let p = problems(d.path());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("bad1.json"), "{p:?}");
    }
}
