//! Word-level changes between two lines.

use similar::{Algorithm, DiffOp, capture_diff_slices};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordOp {
    Same(String),
    Del(String),
    Ins(String),
}

/// Lines longer than this (in chars) are never paired.
pub const MAX_LINE: usize = 2000;
/// Lines with more pieces than this are never paired (keeps big diffs fast).
pub const MAX_TOKENS: usize = 400;

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Word,
    Space,
    Punct,
}

fn kind(c: char) -> Kind {
    if c.is_alphanumeric() || c == '_' {
        Kind::Word
    } else if c.is_whitespace() {
        Kind::Space
    } else {
        Kind::Punct
    }
}

/// Split into runs of word chars, spaces, or punctuation.
fn tokens(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut cur: Option<Kind> = None;
    for (i, c) in line.char_indices() {
        let k = kind(c);
        if cur != Some(k) {
            if cur.is_some() {
                out.push(&line[start..i]);
            }
            start = i;
            cur = Some(k);
        }
    }
    if cur.is_some() {
        out.push(&line[start..]);
    }
    out
}

fn is_space(t: &str) -> bool {
    t.trim().is_empty()
}

/// Word-level ops that turn `old` into `new`, or `None` when the lines
/// are too different (or too long) to be shown as one changed line.
pub fn word_ops(old: &str, new: &str) -> Option<Vec<WordOp>> {
    if old.chars().count() > MAX_LINE || new.chars().count() > MAX_LINE {
        return None;
    }
    let ot = tokens(old);
    let nt = tokens(new);
    if ot.len() > MAX_TOKENS || nt.len() > MAX_TOKENS {
        return None;
    }

    let mut kept = 0usize;
    let mut out: Vec<WordOp> = Vec::new();
    let mut same = String::new();
    let mut del = String::new();
    let mut ins = String::new();
    // Close the open run of changes: one Del, then one Ins.
    fn flush(out: &mut Vec<WordOp>, same: &mut String, del: &mut String, ins: &mut String) {
        if !same.is_empty() {
            out.push(WordOp::Same(std::mem::take(same)));
        }
        if !del.is_empty() {
            out.push(WordOp::Del(std::mem::take(del)));
        }
        if !ins.is_empty() {
            out.push(WordOp::Ins(std::mem::take(ins)));
        }
    }

    for op in capture_diff_slices(Algorithm::Myers, &ot, &nt) {
        match op {
            DiffOp::Equal { old_index, len, .. } => {
                if !del.is_empty() || !ins.is_empty() {
                    flush(&mut out, &mut same, &mut del, &mut ins);
                }
                for t in &ot[old_index..old_index + len] {
                    kept += usize::from(!is_space(t));
                    same.push_str(t);
                }
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => {
                flush(&mut out, &mut same, &mut String::new(), &mut String::new());
                ot[old_index..old_index + old_len]
                    .iter()
                    .for_each(|t| del.push_str(t));
            }
            DiffOp::Insert {
                new_index, new_len, ..
            } => {
                flush(&mut out, &mut same, &mut String::new(), &mut String::new());
                nt[new_index..new_index + new_len]
                    .iter()
                    .for_each(|t| ins.push_str(t));
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                flush(&mut out, &mut same, &mut String::new(), &mut String::new());
                ot[old_index..old_index + old_len]
                    .iter()
                    .for_each(|t| del.push_str(t));
                nt[new_index..new_index + new_len]
                    .iter()
                    .for_each(|t| ins.push_str(t));
            }
        }
    }
    flush(&mut out, &mut same, &mut del, &mut ins);

    let count = |toks: &[&str]| toks.iter().filter(|t| !is_space(t)).count();
    let total = count(&ot).max(count(&nt));
    (total > 0 && kept * 2 >= total).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old_of(ops: &[WordOp]) -> String {
        ops.iter()
            .filter_map(|o| match o {
                WordOp::Same(t) | WordOp::Del(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    fn new_of(ops: &[WordOp]) -> String {
        ops.iter()
            .filter_map(|o| match o {
                WordOp::Same(t) | WordOp::Ins(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn value_change_marks_only_the_value() {
        let ops = word_ops("int max = 10;", "int max = 20;").unwrap();
        let changed: Vec<&WordOp> = ops
            .iter()
            .filter(|o| !matches!(o, WordOp::Same(_)))
            .collect();
        assert_eq!(changed.len(), 2);
        assert_eq!(changed[0], &WordOp::Del("10".into()));
        assert_eq!(changed[1], &WordOp::Ins("20".into()));
    }

    #[test]
    fn added_word_is_insert_only() {
        let ops = word_ops("return err(ctx, 10);", "return err(ctx, 10, retry);").unwrap();
        assert!(ops.iter().all(|o| !matches!(o, WordOp::Del(_))));
        assert!(
            ops.iter()
                .any(|o| matches!(o, WordOp::Ins(t) if t.contains("retry")))
        );
    }

    #[test]
    fn ops_rebuild_both_lines() {
        for (a, b) in [
            ("int max = 10;", "int max = 20;"),
            ("return err(ctx, 10);", "return err(ctx, 10, retry);"),
            ("a b c", "a x c"),
        ] {
            let ops = word_ops(a, b).unwrap();
            assert_eq!(old_of(&ops), a);
            assert_eq!(new_of(&ops), b);
        }
    }

    #[test]
    fn unrelated_lines_do_not_pair() {
        assert_eq!(word_ops("foo(bar)", "while (x) { y }"), None);
    }

    #[test]
    fn long_lines_do_not_pair() {
        let long = "a ".repeat(1500);
        assert_eq!(word_ops(&long, &long), None);
    }

    #[test]
    fn multibyte_text_is_safe() {
        let a = "let s = \"héllo\";";
        let b = "let s = \"héllo wörld\";";
        let ops = word_ops(a, b).unwrap();
        assert_eq!(old_of(&ops), a);
        assert_eq!(new_of(&ops), b);
    }

    #[test]
    fn very_wide_lines_do_not_pair() {
        let line = "a b ".repeat(300);
        assert_eq!(word_ops(&line, &line), None);
    }
}
