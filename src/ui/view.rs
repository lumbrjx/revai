//! The display model: notes and diff merged into what the screen shows.

use crate::blockview::{Row, classic_rows, rows, summary};
use crate::notes::{Attached, BlockNote, Notes, Word, attach};
use crate::unidiff::{FileDiff, FileStatus};

#[derive(Debug, Clone)]
pub struct BlockView {
    pub rows: Vec<Row>,
    pub classic_rows: Vec<Row>,
    pub summary: Vec<String>,
    pub note: Option<Attached>,
    /// First and last new-side line number in this block ((0, 0) if none).
    pub new_span: (u32, u32),
}

#[derive(Debug, Clone)]
pub struct FileView {
    pub path: String,
    pub status: FileStatus,
    pub added: usize,
    pub removed: usize,
    pub binary: bool,
    pub blocks: Vec<BlockView>,
    pub has_note: bool,
    /// Syntax colors, filled in by the background worker when ready.
    pub colors: Option<crate::ui::colors::FileColors>,
}

/// One step of the story, resolved to rows on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// The file in the diff, if the step's path is in it.
    pub file: Option<usize>,
    pub path: String,
    pub lines: (u32, u32),
    /// (block index, index into that block's `rows`), changed rows only.
    pub rows: Vec<(usize, usize)>,
    pub why: String,
    pub what: Option<String>,
}

/// A link between two steps of the story (0-based): `from` affects `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepLink {
    pub from: usize,
    pub to: usize,
    pub why: String,
}

#[derive(Debug, Clone)]
pub struct View {
    pub id: Option<String>,
    pub why: String,
    /// Where we are: the repo folder, plus the folder inside it if any.
    /// Set by `main`; empty in tests.
    pub place: String,
    pub files: Vec<FileView>,
    pub orphans: Vec<BlockNote>,
    pub words: Vec<Word>,
    /// The change told in order, for Play. Never empty when there are
    /// changed rows: without a story, one step per block.
    pub story: Vec<Step>,
    /// Which step affects which. The links of the notes that point at real
    /// steps; a chain in story order when the notes have none.
    pub links: Vec<StepLink>,
    /// The agent wrote a list of links (it may be empty). When false, `links` is a chain in
    /// story order that revai made up.
    pub links_given: bool,
}

/// Where a row sits in the new file. A removed row sits at the next new
/// line below it.
fn positions(rows: &[Row]) -> Vec<Option<u32>> {
    let own = |r: &Row| match r {
        Row::Context { new_no, .. } | Row::Added { new_no, .. } | Row::Changed { new_no, .. } => {
            *new_no
        }
        Row::Removed { .. } => None,
    };
    let mut out: Vec<Option<u32>> = rows.iter().map(own).collect();
    let mut next: Option<u32> = None;
    for i in (0..rows.len()).rev() {
        match out[i] {
            Some(n) => next = Some(n),
            None => out[i] = next,
        }
    }
    let mut prev: Option<u32> = None;
    for (i, r) in rows.iter().enumerate() {
        if let Some(n) = own(r) {
            prev = Some(n);
        } else if out[i].is_none() {
            out[i] = prev.map(|p| p + 1);
        }
    }
    out
}

fn is_change(r: &Row) -> bool {
    !matches!(r, Row::Context { .. })
}

fn resolve_story(notes: Option<&Notes>, files: &[FileView]) -> Vec<Step> {
    let steps = notes.map(|n| n.story.as_slice()).unwrap_or_default();
    if steps.is_empty() {
        return default_story(files);
    }
    let mut taken: std::collections::HashSet<(usize, usize, usize)> = Default::default();
    steps
        .iter()
        .map(|st| {
            let (a, b) = (st.lines[0], st.lines[1]);
            let file = files.iter().position(|f| f.path == st.file);
            let mut rows = Vec::new();
            if let Some(fi) = file {
                for (bi, block) in files[fi].blocks.iter().enumerate() {
                    for (ri, pos) in positions(&block.rows).into_iter().enumerate() {
                        let inside = pos.is_some_and(|p| (a..=b).contains(&p));
                        if inside && is_change(&block.rows[ri]) && taken.insert((fi, bi, ri)) {
                            rows.push((bi, ri));
                        }
                    }
                }
            }
            Step {
                file,
                path: st.file.clone(),
                lines: (a, b),
                rows,
                why: st.why.clone(),
                what: st.what.clone(),
            }
        })
        .collect()
}

/// The links of the story as step indexes. The agent's list is used only when the story is
/// the agent's too (its step numbers mean nothing for the one-step-per-block story revai makes
/// up). Links that point at a missing step or at themselves are left out, repeated pairs are
/// merged. No list of links: a chain in story order. Cycles stay here, the map breaks them.
/// Returns the links and whether they came from the agent.
fn resolve_links(notes: Option<&Notes>, story: &[Step]) -> (Vec<StepLink>, bool) {
    let given = notes
        .filter(|n| !n.story.is_empty())
        .and_then(|n| n.links.as_deref());
    let Some(given) = given else {
        let chain = (1..story.len())
            .map(|i| StepLink {
                from: i - 1,
                to: i,
                why: story[i].why.clone(),
            })
            .collect();
        return (chain, false);
    };
    let mut merged: std::collections::BTreeMap<(usize, usize), String> = Default::default();
    for l in given {
        let (from, to) = (l.from as usize, l.to as usize);
        if from == 0 || to == 0 || from > story.len() || to > story.len() || from == to {
            continue;
        }
        let why = merged.entry((from - 1, to - 1)).or_default();
        if !l.why.is_empty() {
            if !why.is_empty() {
                why.push_str("; ");
            }
            why.push_str(&l.why);
        }
    }
    let links = merged
        .into_iter()
        .map(|((from, to), why)| StepLink { from, to, why })
        .collect();
    (links, true)
}

/// No story in the notes: one step per block, in file order.
fn default_story(files: &[FileView]) -> Vec<Step> {
    let mut out = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        for (bi, block) in f.blocks.iter().enumerate() {
            let rows: Vec<(usize, usize)> = (0..block.rows.len())
                .filter(|&ri| is_change(&block.rows[ri]))
                .map(|ri| (bi, ri))
                .collect();
            if rows.is_empty() {
                continue;
            }
            let why = block
                .note
                .as_ref()
                .and_then(|n| n.note.reason.clone())
                .unwrap_or_else(|| format!("Next change in {}.", f.path));
            out.push(Step {
                file: Some(fi),
                path: f.path.clone(),
                lines: block.new_span,
                rows,
                why,
                what: block.note.as_ref().and_then(|n| n.note.what.clone()),
            });
        }
    }
    out
}

pub fn build_view(notes: Option<&Notes>, files: &[FileDiff]) -> View {
    let mut attached = notes.map(|n| attach(n, files)).unwrap_or_default();
    let files = files
        .iter()
        .enumerate()
        .map(|(fi, f)| {
            let (added, removed) = f.counts();
            let blocks: Vec<BlockView> = f
                .blocks
                .iter()
                .enumerate()
                .map(|(bi, b)| {
                    let r = rows(b);
                    let nums = b.lines.iter().filter_map(|l| l.new_no);
                    let new_span = nums.clone().min().zip(nums.max()).unwrap_or((0, 0));
                    BlockView {
                        summary: summary(&r),
                        classic_rows: classic_rows(b),
                        rows: r,
                        note: attached.by_block.remove(&(fi, bi)),
                        new_span,
                    }
                })
                .collect();
            FileView {
                path: f.path().to_string(),
                status: f.status,
                added,
                removed,
                binary: f.binary,
                has_note: blocks.iter().any(|b| b.note.is_some()),
                colors: None,
                blocks,
            }
        })
        .collect::<Vec<FileView>>();
    let story = resolve_story(notes, &files);
    let (links, links_given) = resolve_links(notes, &story);
    View {
        story,
        links,
        links_given,
        place: String::new(),
        id: notes.map(|n| n.id.clone()),
        why: notes.map(|n| n.why.clone()).unwrap_or_default(),
        files,
        orphans: attached.orphans,
        words: notes.map(|n| n.words.clone()).unwrap_or_default(),
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;
    use crate::notes::{Notes, parse as parse_notes};
    use crate::unidiff::parse;

    /// Two files. File 0 has two blocks and a note on its first block.
    pub const DIFF: &str = "\
diff --git a/src/buf.c b/src/buf.c
--- a/src/buf.c
+++ b/src/buf.c
@@ -38,3 +38,4 @@
 size_t cap = buf->cap;
-int max = 10;
+int max = 20;
+if (n > cap) return -1;
 memcpy(dst, src, n);
@@ -80,2 +81,2 @@
 keep();
-old();
+new();
diff --git a/src/other.c b/src/other.c
--- a/src/other.c
+++ b/src/other.c
@@ -1,2 +1,3 @@
 a
+b
 c
";

    pub const NOTES: &str = r#"{
  "id": "a3f9", "created": "2026-12-14T10:40:00Z", "title": "t",
  "source": {"kind": "worktree"}, "why": "lets users upload in chunks",
  "blocks": [{"file": "src/buf.c", "line": 40, "anchor": "if (n > cap) return -1;",
    "reason": "copy could overflow", "see": ["src/other.c:2", "nowhere.c:1"]}],
  "words": [{"word": "overflow", "meaning": "writing past the end"}]
}"#;

    pub fn notes() -> Notes {
        parse_notes(NOTES).unwrap()
    }

    pub fn view() -> View {
        build_view(Some(&notes()), &parse(DIFF))
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::*;
    use super::*;
    use crate::notes::parse as parse_notes;
    use crate::unidiff::{FileStatus, parse};

    #[test]
    fn build_view_counts_and_notes() {
        let v = view();
        assert_eq!(v.why, "lets users upload in chunks");
        assert_eq!(v.id.as_deref(), Some("a3f9"));
        assert_eq!(v.files.len(), 2);
        let f = &v.files[0];
        assert_eq!((f.added, f.removed), (3, 2));
        assert_eq!(f.status, FileStatus::Modified);
        assert!(f.has_note);
        assert!(f.blocks[0].note.is_some());
        assert!(f.blocks[1].note.is_none());
        assert!(!v.files[1].has_note);
        assert_eq!(v.words.len(), 1);
    }

    fn with_story(story: &str) -> View {
        let json = NOTES.replacen(
            "\"blocks\":",
            &format!("\"story\": {story},\n  \"blocks\":"),
            1,
        );
        let n = parse_notes(&json).unwrap();
        build_view(Some(&n), &parse(DIFF))
    }

    #[test]
    fn story_steps_own_rows_by_line() {
        let v = with_story(
            r#"[{"file":"src/buf.c","lines":[40,40],"why":"guard first"},
                {"file":"src/buf.c","lines":[38,82],"why":"then the rest"}]"#,
        );
        assert_eq!(v.story.len(), 2);
        assert_eq!(v.story[0].file, Some(0));
        assert_eq!(v.story[0].rows, vec![(0, 2)]);
        assert_eq!(v.story[1].rows, vec![(0, 1), (1, 1)]);
        assert_eq!(v.story[0].why, "guard first");
    }

    fn with_links(links: &str) -> View {
        let json = NOTES.replacen(
            "\"blocks\":",
            &format!(
                "\"story\": [{{\"file\":\"src/buf.c\",\"lines\":[40,40],\"why\":\"one\"}},\
                 {{\"file\":\"src/buf.c\",\"lines\":[82,82],\"why\":\"two\"}},\
                 {{\"file\":\"src/other.c\",\"lines\":[2,2],\"why\":\"three\"}}],\n  \"links\": {links},\n  \"blocks\":"
            ),
            1,
        );
        build_view(Some(&parse_notes(&json).unwrap()), &parse(DIFF))
    }

    fn pairs(v: &View) -> Vec<(usize, usize, &str)> {
        v.links.iter().map(|l| (l.from, l.to, l.why.as_str())).collect()
    }

    #[test]
    fn links_keep_valid_ones_only() {
        let v = with_links(
            r#"[{"from":1,"to":3,"why":"a"},{"from":0,"to":2,"why":"zero"},
                {"from":2,"to":2,"why":"self"},{"from":2,"to":9,"why":"far"},
                {"from":3,"to":1,"why":"back"}]"#,
        );
        assert_eq!(pairs(&v), vec![(0, 2, "a"), (2, 0, "back")]);
    }

    #[test]
    fn repeated_links_merge_their_reasons() {
        let v = with_links(
            r#"[{"from":1,"to":2,"why":"first"},{"from":2,"to":3,"why":"x"},{"from":1,"to":2,"why":"second"}]"#,
        );
        assert_eq!(pairs(&v), vec![(0, 1, "first; second"), (1, 2, "x")]);
    }

    #[test]
    fn no_links_key_makes_a_chain_with_the_step_reasons() {
        let json = NOTES.replacen(
            "\"blocks\":",
            "\"story\": [{\"file\":\"src/buf.c\",\"lines\":[40,40],\"why\":\"one\"},\
             {\"file\":\"src/buf.c\",\"lines\":[82,82],\"why\":\"two\"},\
             {\"file\":\"src/other.c\",\"lines\":[2,2],\"why\":\"three\"}],\n  \"blocks\":",
            1,
        );
        let v = build_view(Some(&parse_notes(&json).unwrap()), &parse(DIFF));
        assert_eq!(pairs(&v), vec![(0, 1, "two"), (1, 2, "three")]);
        assert!(!v.links_given);
    }

    #[test]
    fn an_explicit_empty_list_means_no_links() {
        let v = with_links("[]");
        assert!(v.links.is_empty(), "the agent said the steps are independent");
        assert!(v.links_given);
    }

    #[test]
    fn a_list_of_unusable_links_means_no_links() {
        for l in [r#"[{"from":"1","to":"3"}]"#, r#"[{"from":0,"to":9}]"#, r#"[5, null]"#] {
            let v = with_links(l);
            assert!(v.links.is_empty(), "{l}");
            assert!(v.links_given, "{l}");
        }
    }

    #[test]
    fn links_without_a_story_are_not_applied_to_the_block_steps() {
        let json = NOTES.replacen(
            "\"blocks\":",
            "\"links\": [{\"from\":1,\"to\":3,\"why\":\"agent step numbers\"}],\n  \"blocks\":",
            1,
        );
        let v = build_view(Some(&parse_notes(&json).unwrap()), &parse(DIFF));
        assert_eq!(v.story.len(), 3);
        assert_eq!(pairs(&v)[0].2, "Next change in src/buf.c.", "a chain of the block steps");
        assert!(!v.links_given);
    }

    #[test]
    fn only_bad_links_still_leave_the_map_empty_of_links() {
        let v = with_links(r#"[{"from":1,"to":1,"why":"self"}]"#);
        assert!(v.links.is_empty());
    }

    #[test]
    fn no_story_makes_a_chain_over_the_block_steps() {
        let v = view();
        assert_eq!(v.story.len(), 3);
        assert_eq!(
            pairs(&v),
            vec![(0, 1, "Next change in src/buf.c."), (1, 2, "Next change in src/other.c.")]
        );
    }

    #[test]
    fn no_notes_make_a_chain_too() {
        let v = build_view(None, &parse(DIFF));
        assert_eq!(v.links.len(), v.story.len().saturating_sub(1));
    }

    #[test]
    fn story_step_in_missing_file_has_no_rows() {
        let v = with_story(r#"[{"file":"nope.c","lines":[1,9],"why":"w"}]"#);
        assert_eq!(v.story[0].file, None);
        assert!(v.story[0].rows.is_empty());
    }

    #[test]
    fn removed_row_sits_at_the_next_new_line() {
        let d = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,3 +1,2 @@\n a\n-gone\n c\n";
        let n = parse_notes(&NOTES.replacen(
            "\"blocks\":",
            "\"story\": [{\"file\":\"f\",\"lines\":[2,2],\"why\":\"w\"}],\n  \"blocks\":",
            1,
        ))
        .unwrap();
        let v = build_view(Some(&n), &parse(d));
        assert_eq!(v.story[0].rows, vec![(0, 1)]);
    }

    #[test]
    fn default_story_is_one_step_per_block() {
        let v = view();
        assert_eq!(v.story.len(), 3);
        assert_eq!(v.story[0].why, "copy could overflow");
        assert_eq!(v.story[1].why, "Next change in src/buf.c.");
        assert_eq!(v.story[2].file, Some(1));
    }

    #[test]
    fn build_view_without_notes_still_marks() {
        let v = build_view(None, &parse(DIFF));
        assert_eq!(v.id, None);
        assert!(v.files.iter().all(|f| !f.has_note));
        assert_eq!(v.files[0].blocks[0].summary, ["+1 line", "max: 10 -> 20"]);
        assert_eq!(v.files[0].blocks[0].new_span, (38, 41));
    }
}
