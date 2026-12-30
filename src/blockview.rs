//! Turn a diff block into display rows, and a short list of what changed.

use crate::unidiff::{Block, DiffLine, LineKind};
use crate::worddiff::{WordOp, word_ops};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Context {
        old_no: Option<u32>,
        new_no: Option<u32>,
        text: String,
    },
    Added {
        new_no: Option<u32>,
        text: String,
    },
    Removed {
        old_no: Option<u32>,
        text: String,
    },
    Changed {
        old_no: Option<u32>,
        new_no: Option<u32>,
        ops: Vec<WordOp>,
    },
}

/// How many added lines after the last match we try for each removed line.
const WINDOW: usize = 8;
/// Most entries `summary` returns before "+N more".
const MAX_SUMMARY: usize = 6;

fn plain(l: &DiffLine) -> Row {
    match l.kind {
        LineKind::Context => Row::Context {
            old_no: l.old_no,
            new_no: l.new_no,
            text: l.text.clone(),
        },
        LineKind::Added => Row::Added {
            new_no: l.new_no,
            text: l.text.clone(),
        },
        LineKind::Removed => Row::Removed {
            old_no: l.old_no,
            text: l.text.clone(),
        },
    }
}

/// Rows exactly as git shows them: no pairing.
pub fn classic_rows(block: &Block) -> Vec<Row> {
    block.lines.iter().map(plain).collect()
}

/// Rows where a removed line that is mostly the same as an added line
/// becomes one `Changed` row with word-level ops.
pub fn rows(block: &Block) -> Vec<Row> {
    let mut out = Vec::new();
    let lines = &block.lines;
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != LineKind::Removed {
            out.push(plain(&lines[i]));
            i += 1;
            continue;
        }
        // A run of removed lines, then the run of added lines after it.
        let rem_end = lines[i..]
            .iter()
            .position(|l| l.kind != LineKind::Removed)
            .map_or(lines.len(), |p| i + p);
        let add_end = lines[rem_end..]
            .iter()
            .position(|l| l.kind != LineKind::Added)
            .map_or(lines.len(), |p| rem_end + p);
        out.extend(pair_run(&lines[i..rem_end], &lines[rem_end..add_end]));
        i = add_end;
    }
    out
}

fn pair_run(removed: &[DiffLine], added: &[DiffLine]) -> Vec<Row> {
    let mut out = Vec::new();
    let mut pending: Vec<&DiffLine> = Vec::new();
    let mut next_add = 0;
    for r in removed {
        let found = (next_add..added.len().min(next_add + WINDOW))
            .find_map(|k| word_ops(&r.text, &added[k].text).map(|ops| (k, ops)));
        let Some((k, ops)) = found else {
            pending.push(r);
            continue;
        };
        out.extend(pending.drain(..).map(plain));
        out.extend(added[next_add..k].iter().map(plain));
        out.push(Row::Changed {
            old_no: r.old_no,
            new_no: added[k].new_no,
            ops,
        });
        next_add = k + 1;
    }
    out.extend(pending.drain(..).map(plain));
    out.extend(added[next_add..].iter().map(plain));
    out
}

fn lines_label(sign: char, n: usize) -> String {
    format!("{sign}{n} line{}", if n == 1 { "" } else { "s" })
}

fn clean(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == ',' || c == ';')
}

/// The name being assigned just before `before`, like `max` in `int max = `.
fn ident_before(before: &str) -> Option<&str> {
    let t = before.trim_end();
    let t = t.strip_suffix(['=', ':'])?.trim_end();
    let start = t
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_alphanumeric() || *c == '_')
        .last()
        .map(|(i, _)| i)?;
    Some(&t[start..])
}

/// Short lines for the Changes row, like `+1 line` and `max: 10 -> 20`.
pub fn summary(rows: &[Row]) -> Vec<String> {
    let added = rows
        .iter()
        .filter(|r| matches!(r, Row::Added { .. }))
        .count();
    let removed = rows
        .iter()
        .filter(|r| matches!(r, Row::Removed { .. }))
        .count();
    let mut out = Vec::new();
    if added > 0 {
        out.push(lines_label('+', added));
    }
    if removed > 0 {
        out.push(lines_label('-', removed));
    }
    let counted = out.len();
    for row in rows {
        let Row::Changed { ops, .. } = row else {
            continue;
        };
        let mut before = String::new();
        let mut i = 0;
        while i < ops.len() {
            match &ops[i] {
                WordOp::Same(t) => before.push_str(t),
                WordOp::Del(d) => {
                    let ins = match ops.get(i + 1) {
                        Some(WordOp::Ins(n)) => Some(n),
                        _ => None,
                    };
                    let (d_txt, n_txt) = (clean(d), ins.map_or("", |n| clean(n)));
                    let entry = match (d_txt.is_empty(), n_txt.is_empty()) {
                        (false, false) => {
                            let p = ident_before(&before)
                                .map(|id| format!("{id}: "))
                                .unwrap_or_default();
                            Some(format!("{p}{d_txt} -> {n_txt}"))
                        }
                        (false, true) => Some(format!("removed: {d_txt}")),
                        (true, false) => Some(format!("added: {n_txt}")),
                        (true, true) => None,
                    };
                    out.extend(entry);
                    before.push_str(d);
                    if ins.is_some() {
                        i += 1;
                    }
                }
                WordOp::Ins(n) => {
                    if !clean(n).is_empty() {
                        out.push(format!("added: {}", clean(n)));
                    }
                }
            }
            i += 1;
        }
    }
    // Merge identical word-level entries: "added: x" three times becomes one.
    let mut merged: Vec<(String, usize)> = Vec::new();
    for e in out.split_off(counted) {
        match merged.iter_mut().find(|(t, _)| *t == e) {
            Some((_, n)) => *n += 1,
            None => merged.push((e, 1)),
        }
    }
    out.extend(
        merged
            .into_iter()
            .map(|(t, n)| if n > 1 { format!("{t} (x{n})") } else { t }),
    );
    if out.len() > MAX_SUMMARY {
        let more = out.len() - MAX_SUMMARY;
        out.truncate(MAX_SUMMARY);
        out.push(format!("+{more} more"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unidiff::{Block, DiffLine, LineKind, parse};

    const SAMPLE: &str = "\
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

    fn sample_block() -> Block {
        parse(SAMPLE).remove(0).blocks.remove(0)
    }

    /// Build a block from "+text" / "-text" / " text" lines.
    fn block(lines: &[&str]) -> Block {
        let (mut o, mut n) = (1, 1);
        let lines = lines
            .iter()
            .map(|l| {
                let kind = match &l[..1] {
                    "+" => LineKind::Added,
                    "-" => LineKind::Removed,
                    _ => LineKind::Context,
                };
                let old_no = (kind != LineKind::Added).then_some(o);
                let new_no = (kind != LineKind::Removed).then_some(n);
                o += u32::from(old_no.is_some());
                n += u32::from(new_no.is_some());
                DiffLine {
                    kind,
                    old_no,
                    new_no,
                    text: l[1..].to_string(),
                }
            })
            .collect();
        Block {
            old_start: 1,
            new_start: 1,
            lines,
        }
    }

    fn tag(r: &Row) -> &'static str {
        match r {
            Row::Context { .. } => "ctx",
            Row::Added { .. } => "add",
            Row::Removed { .. } => "del",
            Row::Changed { .. } => "chg",
        }
    }

    #[test]
    fn max_line_pairs_and_added_line_stays_added() {
        let kinds: Vec<_> = rows(&sample_block()).iter().map(tag).collect();
        assert_eq!(kinds, ["ctx", "chg", "add", "ctx"]);
    }

    #[test]
    fn classic_rows_do_not_pair() {
        let kinds: Vec<_> = classic_rows(&sample_block()).iter().map(tag).collect();
        assert_eq!(kinds, ["ctx", "del", "add", "add", "ctx"]);
    }

    #[test]
    fn rewritten_line_is_not_paired() {
        let b = block(&["-foo(bar)", "+while (x) { y }"]);
        let kinds: Vec<_> = rows(&b).iter().map(tag).collect();
        assert_eq!(kinds, ["del", "add"]);
    }

    #[test]
    fn long_lines_stay_unpaired() {
        let long_a = format!("-{}", "a ".repeat(1500));
        let long_b = format!("+{}", "a ".repeat(1500));
        let b = block(&[&long_a, &long_b]);
        assert!(rows(&b).iter().all(|r| tag(r) != "chg"));
    }

    #[test]
    fn summary_counts_and_changes() {
        assert_eq!(
            summary(&rows(&sample_block())),
            ["+1 line", "max: 10 -> 20"]
        );
    }

    #[test]
    fn summary_added_word() {
        let b = block(&["-return err(ctx, 10);", "+return err(ctx, 10, retry);"]);
        assert_eq!(summary(&rows(&b)), ["added: retry"]);
    }

    #[test]
    fn summary_plural_and_removed() {
        let b = block(&["-alpha", "+beta beta", "+gamma delta"]);
        assert_eq!(summary(&rows(&b)), ["+2 lines", "-1 line"]);
    }

    #[test]
    fn summary_is_capped() {
        let mut lines: Vec<String> = Vec::new();
        for i in 1..=8 {
            lines.push(format!("-let a{i} = {i};"));
        }
        for i in 1..=8 {
            lines.push(format!("+let a{i} = {};", i + 10));
        }
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let s = summary(&rows(&block(&refs)));
        assert_eq!(s.len(), 7);
        assert_eq!(s[0], "a1: 1 -> 11");
        assert_eq!(s[6], "+2 more");
    }

    #[test]
    fn summary_merges_repeated_entries() {
        let b = block(&["-one", "-two", "-three", "+one x", "+two x", "+three x"]);
        assert_eq!(summary(&rows(&b)), ["added: x (x3)"]);
    }
}
