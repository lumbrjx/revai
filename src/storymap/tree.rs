//! The story as a tree: each step under the step that affects it. Pure.
use super::layout::{Layout, analyze};
use super::text::{clean, dw, fit, fit_left, hang, wrap};
use super::{Link, Map, Mark, Region, Span, SpanKind, StepInfo, lines_label, mark_glyph};

struct Ctx<'a> {
    steps: &'a [StepInfo],
    marks: &'a [Mark],
    a: &'a Layout,
    width: usize,
    map: Map,
}

impl Ctx<'_> {
    fn mark(&self, i: usize) -> Mark {
        self.marks.get(i).copied().unwrap_or(Mark::Later)
    }

    /// One line of a step's block. `branch` is how many columns of it are branch glyphs.
    fn emit(&mut self, line: String, step: usize, branch: usize) {
        let row = self.map.lines.len();
        let total = dw(&line);
        let kind = match self.mark(step) {
            Mark::Now => Some(SpanKind::Now),
            Mark::Done => Some(SpanKind::Done),
            Mark::Later => None,
        };
        if let Some(kind) = kind {
            self.map.spans.push(Span { row, start: 0, end: total, kind });
        }
        if branch > 0 {
            let hot = self.mark(step) == Mark::Now
                || self.a.parent[step].is_some_and(|p| self.mark(p) == Mark::Now);
            let kind = if hot { SpanKind::LinkNow } else { SpanKind::Link };
            self.map.spans.push(Span { row, start: 0, end: branch.min(total), kind });
        }
        self.map.regions.push(Region { row, start: 0, end: total, step });
        self.map.lines.push(line);
        self.map.row_step.push(Some(step));
    }

    fn walk(&mut self, step: usize, prefix: &str, last: bool, depth: usize) {
        let connector = match (depth, last) {
            (0, _) => "",
            (_, true) => "└─ ",
            (_, false) => "├─ ",
        };
        let lead = format!("{prefix}{connector}");
        let head = format!("{} {}  ", mark_glyph(self.mark(step)), step + 1);
        let room = self.width.saturating_sub(dw(&lead) + dw(&head)).max(4);
        let path = fit_left(&self.steps[step].path, room);
        self.emit(format!("{lead}{head}{path}"), step, dw(&lead));

        let child_prefix = format!(
            "{prefix}{}",
            match (depth, last) {
                (0, _) => "",
                (_, true) => "   ",
                (_, false) => "│  ",
            }
        );
        // a long chain would stair-step off the window: past this depth it stops moving right
        let child_prefix = if dw(&child_prefix) + 3 > self.width.saturating_sub(24) {
            prefix.to_string()
        } else {
            child_prefix
        };
        let kids = self.a.children[step].clone();
        let branch = format!("{child_prefix}{}", if kids.is_empty() { " " } else { "│" });
        let body_lead = format!("{branch}    ");
        let room_body = self.width.saturating_sub(dw(&body_lead)).max(1);

        let mut body: Vec<String> = Vec::new();
        if let Some(par) = self.a.parent[step] {
            for &e in &self.a.incoming[step] {
                let edge = &self.a.edges[e];
                if edge.from == par && !edge.why.is_empty() {
                    body.extend(hang("↳ ", &edge.why, room_body));
                }
            }
        }
        for &e in &self.a.extra[step] {
            let edge = &self.a.edges[e];
            let text = if edge.why.is_empty() {
                format!("also from {}", edge.from + 1)
            } else {
                format!("also from {}: {}", edge.from + 1, edge.why)
            };
            body.extend(hang("↳ ", &text, room_body));
        }
        body.extend(wrap(&lines_label(self.steps[step].lines), room_body));
        if !self.steps[step].text.trim().is_empty() {
            body.extend(wrap(&self.steps[step].text, room_body));
        }
        for l in body {
            self.emit(format!("{body_lead}{l}"), step, dw(&branch));
        }
        for (i, &kid) in kids.iter().enumerate() {
            self.walk(kid, &child_prefix, i + 1 == kids.len(), depth + 1);
        }
    }
}

pub fn tree(steps: &[StepInfo], links: &[Link], marks: &[Mark], width: usize) -> Map {
    let a = analyze(steps.len(), links);
    let mut cx = Ctx { steps, marks, a: &a, width, map: Map::default() };
    for &root in &a.roots {
        cx.walk(root, "", true, 0);
    }
    let mut map = cx.map;
    // no control characters, and no line wider than the window
    for i in 0..map.lines.len() {
        let mut line = clean(&map.lines[i]);
        if dw(&line) > width {
            line = fit(&line, width);
        }
        let total = dw(&line);
        map.lines[i] = line;
        for sp in map.spans.iter_mut().filter(|s| s.row == i) {
            sp.end = sp.end.min(total);
            sp.start = sp.start.min(sp.end);
        }
    }
    map.spans.retain(|s| s.start < s.end);
    for r in map.regions.iter_mut() {
        r.end = r.end.min(dw(&map.lines[r.row]));
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storymap::{SpanKind, text::dw};

    fn step(path: &str, lines: (u32, u32), text: &str) -> StepInfo {
        StepInfo { path: path.into(), lines, text: text.into() }
    }

    fn l(from: usize, to: usize, why: &str) -> Link {
        Link { from, to, why: why.into() }
    }

    fn three() -> (Vec<StepInfo>, Vec<Link>) {
        (
            vec![
                step("src/a.rs", (3, 9), "adds x"),
                step("src/b.rs", (1, 1), "uses x"),
                step("README.md", (1, 2), "docs"),
            ],
            vec![l(0, 1, "b calls a"), l(1, 2, "docs describe b")],
        )
    }

    #[test]
    fn chain_draws_branches_and_reasons() {
        let (s, k) = three();
        let m = tree(&s, &k, &[Mark::Done, Mark::Now, Mark::Later], 60);
        let expect = [
            "✓ 1  src/a.rs",
            "│    lines 3 to 9",
            "│    adds x",
            "└─ ▶ 2  src/b.rs",
            "   │    ↳ b calls a",
            "   │    line 1",
            "   │    uses x",
            "   └─ ○ 3  README.md",
            "           ↳ docs describe b",
            "           lines 1 to 2",
            "           docs",
        ];
        assert_eq!(m.lines, expect);
    }

    #[test]
    fn fan_out_and_extra_parents() {
        let steps = vec![
            step("a", (1, 1), "one"),
            step("b", (1, 1), "two"),
            step("c", (1, 1), "three"),
        ];
        let m = tree(&steps, &[l(0, 2, "x"), l(1, 2, "y")], &[Mark::Later; 3], 50);
        let text = m.lines.join("\n");
        assert!(text.contains("├─ ○ 3") || text.contains("└─ ○ 3"), "{text}");
        assert!(text.contains("↳ x"), "{text}");
        assert!(text.contains("↳ also from 2: y"), "{text}");
        assert!(text.find("○ 2").is_some(), "step 2 is a root of its own");
    }

    #[test]
    fn lines_fit_the_width() {
        let (mut s, k) = three();
        s[0].path = "src/長い/ディレクトリ/とても長い名前のファイル.rs".into();
        s[1].text = "a long sentence that has to wrap several times inside a narrow window".into();
        for w in [12, 20, 33, 60, 120] {
            let m = tree(&s, &k, &[Mark::Later; 3], w);
            for line in &m.lines {
                assert!(dw(line) <= w, "width {w}: {line:?}");
                assert!(!line.chars().any(char::is_control));
            }
            assert_eq!(m.row_step.len(), m.lines.len());
            for sp in &m.spans {
                assert!(sp.start <= sp.end && sp.end <= dw(&m.lines[sp.row]), "{sp:?}");
            }
        }
    }

    #[test]
    fn text_is_wrapped_not_cut() {
        let (mut s, k) = three();
        s[1].text = "one two three four five six seven eight nine ten".into();
        let m = tree(&s, &k, &[Mark::Later; 3], 30);
        let text = m.lines.join(" ");
        for word in ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"] {
            assert!(text.contains(word), "{word}");
        }
        assert!(!text.contains("..."));
    }

    #[test]
    fn marks_follow_the_play_state() {
        let (s, k) = three();
        let m = tree(&s, &k, &[Mark::Done, Mark::Now, Mark::Later], 60);
        let on = |kind: SpanKind| -> Vec<usize> {
            let mut rows: Vec<usize> = m.spans.iter().filter(|x| x.kind == kind).map(|x| x.row).collect();
            rows.dedup();
            rows
        };
        assert_eq!(on(SpanKind::Done), [0, 1, 2]);
        assert_eq!(on(SpanKind::Now)[0], 3);
        assert!(on(SpanKind::LinkNow).contains(&4), "the link into the current step is lit");
        assert!(on(SpanKind::Link).contains(&1), "a plain link");
        assert!(m.lines[7].contains('○'));
    }

    #[test]
    fn row_step_covers_every_node_line() {
        let (s, k) = three();
        let m = tree(&s, &k, &[Mark::Later; 3], 60);
        assert_eq!(m.row_step.len(), m.lines.len());
        assert_eq!(m.row_step[0], Some(0));
        assert_eq!(m.row_step[3], Some(1));
        assert_eq!(m.row_step[10], Some(2));
        assert!(m.row_step.iter().all(Option::is_some));
    }

    #[test]
    fn one_step_and_no_links_work() {
        let m = tree(&[step("a.rs", (1, 1), "only")], &[], &[Mark::Later], 40);
        assert_eq!(m.lines[0], "○ 1  a.rs");
        let m = tree(&[], &[], &[], 40);
        assert!(m.lines.is_empty());
        let (s, _) = three();
        let m = tree(&s, &[], &[Mark::Later; 3], 40);
        assert_eq!(m.lines.iter().filter(|x| x.contains("  ")).count() >= 3, true);
        assert_eq!(m.row_step.iter().flatten().max(), Some(&2));
    }

    #[test]
    fn thirty_steps_work() {
        let steps: Vec<StepInfo> = (0..30).map(|i| step(&format!("f{i}.rs"), (1, 2), "x")).collect();
        let links: Vec<Link> = (1..30).map(|i| l(i - 1, i, "next")).collect();
        let m = tree(&steps, &links, &vec![Mark::Later; 30], 80);
        assert!(m.lines.len() >= 30);
        for line in &m.lines {
            assert!(dw(line) <= 80, "{line:?}");
        }
    }

    #[test]
    fn regions_cover_every_node_line_across_its_width() {
        let (s, k) = three();
        let m = tree(&s, &k, &[Mark::Later; 3], 60);
        for (row, line) in m.lines.iter().enumerate() {
            let r: Vec<_> = m.regions.iter().filter(|r| r.row == row).collect();
            assert_eq!(r.len(), 1, "row {row}");
            assert_eq!((r[0].start, r[0].end, Some(r[0].step)), (0, dw(line), m.row_step[row]));
        }
    }

    #[test]
    fn a_deep_chain_stays_readable() {
        let steps: Vec<StepInfo> = (0..30).map(|i| step(&format!("src/f{i}.rs"), (1, 2), "x")).collect();
        let links: Vec<Link> = (1..30).map(|i| l(i - 1, i, "next")).collect();
        for w in [40, 60, 90] {
            let m = tree(&steps, &links, &vec![Mark::Later; 30], w);
            for i in 0..30 {
                let head = format!("○ {}  ", i + 1);
                assert!(m.lines.iter().any(|x| x.contains(&head) && x.ends_with(&format!("f{i}.rs"))), "width {w}: step {} is cut", i + 1);
            }
            assert!(m.lines.iter().all(|x| !x.ends_with("...")), "width {w}");
        }
    }

    #[test]
    fn cycles_self_and_missing_links_do_not_panic() {
        let (s, _) = three();
        let k = [l(0, 1, "a"), l(1, 0, "back"), l(2, 2, "self"), l(0, 9, "far"), l(1, 2, "b"), l(2, 0, "loop")];
        let m = tree(&s, &k, &[Mark::Later; 3], 50);
        assert!(m.lines.iter().any(|x| x.contains("○ 3")));
    }
}
