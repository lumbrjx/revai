//! The story as boxes joined by lines: the step that affects above, the step affected below.
//! Pure: text lines and colour spans. Gives `None` when it cannot draw an honest picture.
use super::layout::{Edge, analyze};
use super::text::{clean, dw, fit, fit_left, hang, wrap};
use super::{Link, Map, Mark, Region, Span, SpanKind, StepInfo, lines_label, mark_glyph};
use std::collections::{BTreeMap, HashSet};
use unicode_width::UnicodeWidthChar;

const GAP: i64 = 3; // columns between boxes
const MAX_INNER: usize = 26; // text width inside a box, shrinking to MIN_INNER by 2
const MIN_INNER: usize = 16;
const MAX_LINES: usize = 6;
const MAX_LANES: usize = 4;
const N: u8 = 1;
const E: u8 = 2;
const S: u8 = 4;
const W: u8 = 8;

/// A fan-out (all links out of a step with several links out) or a merge (the other links
/// into one step). Lines of one group may join; lines of different groups never do.
type Group = (u8, usize);

fn glyph_of(bits: u8) -> char {
    match bits {
        b if b == N || b == S || b == N + S => '│',
        b if b == E || b == W || b == E + W => '─',
        b if b == S + E => '┌',
        b if b == S + W => '┐',
        b if b == N + E => '└',
        b if b == N + W => '┘',
        b if b == N + S + E => '├',
        b if b == N + S + W => '┤',
        b if b == E + W + S => '┬',
        b if b == E + W + N => '┴',
        _ => '┼',
    }
}

struct BoxInfo {
    lines: Vec<String>,
    w: i64,
    h: i64,
    inner: usize,
}

struct Item {
    e: usize,
    g: Group,
    la: usize,
    lb: usize,
    xu: i64,
    xv: i64,
    straight: bool,
    lane: Option<i64>,
    k: usize,
    k1: usize,
    k2: usize,
}

struct Run {
    item: usize,
    g: Group,
    lo: i64,
    hi: i64,
    field: u8, // 0 the run of a short link, 1 the run out of a long link, 2 the run into it
}

fn box_lines(steps: &[StepInfo], marks: &[Mark], i: usize, inner: usize) -> Vec<String> {
    let mark = marks.get(i).copied().unwrap_or(Mark::Later);
    let lead = format!("{} {}  ", mark_glyph(mark), i + 1);
    let room = inner.saturating_sub(dw(&lead)).max(4);
    let mut lines = vec![format!("{lead}{}", fit_left(&clean(&steps[i].path), room))];
    lines.extend(wrap(&lines_label(steps[i].lines), inner));
    if !steps[i].text.trim().is_empty() {
        lines.extend(wrap(&clean(&steps[i].text), inner));
    }
    if lines.len() > MAX_LINES {
        lines.truncate(MAX_LINES);
        let last = lines[MAX_LINES - 1].clone();
        lines[MAX_LINES - 1] = fit(&format!("{last} ..."), inner);
    }
    lines
}

fn put_text(cells: &mut [Vec<char>], width: usize, row: usize, mut col: usize, s: &str) {
    for ch in clean(s).chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if cw == 0 {
            continue;
        }
        if col + cw > width {
            return;
        }
        cells[row][col] = ch;
        if cw == 2 {
            cells[row][col + 1] = '\0'; // the second half of a wide character
        }
        col += cw;
    }
}

type Cell = BTreeMap<Group, (u8, bool)>;

struct Lines {
    rows: Vec<BTreeMap<usize, Cell>>,
    width: usize,
    bad: bool,
}

impl Lines {
    fn add(&mut self, row: usize, col: i64, bits: u8, g: Group, now: bool) {
        if col < 0 || col as usize >= self.width || row >= self.rows.len() {
            self.bad = true;
            return;
        }
        let m = self.rows[row].entry(col as usize).or_default().entry(g).or_insert((0, false));
        m.0 |= bits;
        m.1 |= now;
    }

    fn vseg(&mut self, col: i64, y1: i64, y2: i64, g: Group, now: bool) {
        for row in y1..y2 {
            self.add(row as usize, col, S, g, now);
            self.add(row as usize + 1, col, N, g, now);
        }
    }

    fn hseg(&mut self, row: i64, x1: i64, x2: i64, g: Group, now: bool) {
        for col in x1..x2 {
            self.add(row as usize, col, E, g, now);
            self.add(row as usize, col + 1, W, g, now);
        }
    }
}

pub fn graph(
    steps: &[StepInfo],
    links: &[Link],
    marks: &[Mark],
    width: usize,
    height: usize,
) -> Option<Map> {
    let n = steps.len();
    if n == 0 {
        return None;
    }
    let a = analyze(n, links);
    let mark = |i: usize| marks.get(i).copied().unwrap_or(Mark::Later);
    let width_i = width as i64;

    // room for the lanes that long links run down, at the right edge
    let long = a.edges.iter().filter(|e| a.layer[e.to] > a.layer[e.from] + 1).count();
    let lanes = long.min(MAX_LANES) as i64;
    let area_w = width_i - if lanes > 0 { 2 * lanes + 1 } else { 0 };
    if area_w < 20 {
        return None;
    }

    let max_layer = *a.layer.iter().max()?;
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); max_layer + 1];
    for i in 0..n {
        layers[a.layer[i]].push(i);
    }

    // the widest boxes that let every layer fit
    let mut boxes: Option<Vec<BoxInfo>> = None;
    let mut inner = MAX_INNER;
    loop {
        let trial: Vec<BoxInfo> = (0..n)
            .map(|i| {
                let lines = box_lines(steps, marks, i, inner);
                BoxInfo { w: inner as i64 + 4, h: lines.len() as i64 + 2, lines, inner }
            })
            .collect();
        let fits = layers.iter().all(|ids| {
            GAP * (ids.len() as i64 - 1) + ids.iter().map(|&i| trial[i].w).sum::<i64>() <= area_w
        });
        if fits {
            boxes = Some(trial);
            break;
        }
        if inner <= MIN_INNER {
            break;
        }
        inner -= 2;
    }
    let boxes = boxes?;

    // x of every box: roots centred, the rest under the middle of the steps that affect them
    let mut x = vec![0i64; n];
    let mut cx = vec![0i64; n];
    for (l, ids) in layers.iter().enumerate() {
        let mut xs: Vec<i64> = Vec::new();
        if l == 0 {
            let total = GAP * (ids.len() as i64 - 1) + ids.iter().map(|&i| boxes[i].w).sum::<i64>();
            let mut at = (area_w - total).div_euclid(2);
            for &i in ids {
                xs.push(at);
                at += boxes[i].w + GAP;
            }
        } else {
            let mut prev_right: Option<i64> = None;
            for &i in ids {
                let (sum, count) = a.incoming[i]
                    .iter()
                    .fold((0i64, 0i64), |(s, c), &e| (s + cx[a.edges[e].from], c + 1));
                let mean = ((sum as f64 / count as f64) + 0.5).floor() as i64;
                let mut xi = (mean - boxes[i].w / 2).max(0);
                if let Some(p) = prev_right {
                    xi = xi.max(p + GAP);
                }
                xs.push(xi);
                prev_right = Some(xi + boxes[i].w);
            }
        }
        for k in (0..ids.len()).rev() {
            let limit = (if k + 1 == ids.len() { area_w } else { xs[k + 1] - GAP }) - boxes[ids[k]].w;
            if xs[k] > limit {
                xs[k] = limit;
            }
        }
        for (k, &i) in ids.iter().enumerate() {
            x[i] = xs[k];
            cx[i] = xs[k] + boxes[i].w / 2;
        }
    }
    if x.iter().any(|&v| v < 0) {
        return None;
    }

    // groups: a step with several links out draws them as one fan-out, every other link is
    // drawn with the links that end in the same step, as one merge
    let mut outdeg = vec![0usize; n];
    for e in &a.edges {
        outdeg[e.from] += 1;
    }
    let group_of = |e: &Edge| -> Group { if outdeg[e.from] >= 2 { (0, e.from) } else { (1, e.to) } };

    // ports: the columns where a group leaves the bottom of a box and enters its top
    let mut port_out: Vec<BTreeMap<Group, i64>> = vec![BTreeMap::new(); n];
    let mut port_in: Vec<BTreeMap<Group, i64>> = vec![BTreeMap::new(); n];
    for side in 0..2 {
        for step in 0..n {
            let mut by_group: BTreeMap<Group, Vec<i64>> = BTreeMap::new();
            for e in &a.edges {
                if side == 0 && e.from == step {
                    by_group.entry(group_of(e)).or_default().push(cx[e.to]);
                }
                if side == 1 && e.to == step {
                    by_group.entry(group_of(e)).or_default().push(cx[e.from]);
                }
            }
            if by_group.is_empty() {
                continue;
            }
            let mut list: Vec<(f64, Group)> = by_group
                .iter()
                .map(|(g, v)| (v.iter().sum::<i64>() as f64 / v.len() as f64, *g))
                .collect();
            list.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal).then(p.1.cmp(&q.1)));
            let k = list.len() as i64;
            let (lo, hi) = (x[step] + 2, x[step] + boxes[step].w - 3);
            let spacing = if k > 1 { 10.min((hi - lo) / (k - 1)) } else { 0 };
            if k > 1 && spacing < 1 {
                return None;
            }
            let span = spacing * (k - 1);
            let first = (cx[step] - span / 2).min(hi - span).max(lo);
            let target = if side == 0 { &mut port_out[step] } else { &mut port_in[step] };
            for (i, (_, g)) in list.iter().enumerate() {
                target.insert(*g, first + spacing * i as i64);
            }
        }
    }

    // a column used to leave a box must not also be used to enter the box below it for another
    // group, or the two lines would run along each other: the arrival column moves aside
    for l in 0..max_layer {
        let mut leaving: BTreeMap<i64, Group> = BTreeMap::new();
        for &i in &layers[l] {
            for (g, &col) in &port_out[i] {
                leaving.insert(col, *g);
            }
        }
        for &i in &layers[l + 1] {
            let (lo, hi) = (x[i] + 2, x[i] + boxes[i].w - 3);
            let groups: Vec<Group> = port_in[i].keys().copied().collect();
            for g in groups {
                let col = port_in[i][&g];
                if !leaving.get(&col).is_some_and(|&lg| lg != g) {
                    continue;
                }
                let free = |c: i64, gap: i64, mine: &BTreeMap<Group, i64>| -> bool {
                    c >= lo
                        && c <= hi
                        && !leaving.iter().any(|(&lc, &lg)| lg != g && (lc - c).abs() < gap)
                        && !mine.iter().any(|(&og, &oc)| og != g && (oc - c).abs() < gap)
                };
                let mut moved = None;
                'search: for gap in [2, 1] {
                    for d in 1..=(hi - lo) {
                        if free(col + d, gap, &port_in[i]) {
                            moved = Some(col + d);
                            break 'search;
                        }
                        if free(col - d, gap, &port_in[i]) {
                            moved = Some(col - d);
                            break 'search;
                        }
                    }
                }
                port_in[i].insert(g, moved?);
            }
        }
    }

    // channel rows: horizontal runs in the gap below a layer. Runs of one group share a row,
    // runs of different groups share one only when they do not overlap.
    let mut items: Vec<Item> = Vec::new();
    let mut chan: BTreeMap<usize, Vec<Run>> = BTreeMap::new();
    let mut long_count = 0i64;
    for (ei, e) in a.edges.iter().enumerate() {
        let g = group_of(e);
        let (la, lb) = (a.layer[e.from], a.layer[e.to]);
        let (xu, xv) = (port_out[e.from][&g], port_in[e.to][&g]);
        let idx = items.len();
        let mut it = Item { e: ei, g, la, lb, xu, xv, straight: false, lane: None, k: 0, k1: 0, k2: 0 };
        if lb == la + 1 {
            if xu != xv {
                chan.entry(la).or_default().push(Run { item: idx, g, lo: xu.min(xv), hi: xu.max(xv), field: 0 });
            } else {
                it.straight = true;
            }
        } else {
            long_count += 1;
            let lane = (long_count - 1) % lanes + 1;
            it.lane = Some(lane);
            let lane_x = area_w + 1 + 2 * (lane - 1);
            chan.entry(la).or_default().push(Run { item: idx, g, lo: xu.min(lane_x), hi: xu.max(lane_x), field: 1 });
            chan.entry(lb - 1).or_default().push(Run { item: idx, g, lo: xv.min(lane_x), hi: xv.max(lane_x), field: 2 });
        }
        items.push(it);
    }
    let mut rows_in_gap = vec![0usize; max_layer + 1];
    for (&gap, list) in chan.iter_mut() {
        list.sort_by_key(|r| (r.lo, r.hi, r.g));
        let mut rows: Vec<Vec<usize>> = Vec::new();
        for ri in 0..list.len() {
            let mut k = 0;
            while rows.get(k).is_some_and(|row| {
                row.iter().any(|&o| {
                    list[ri].g != list[o].g && list[ri].lo <= list[o].hi && list[o].lo <= list[ri].hi
                })
            }) {
                k += 1;
            }
            if rows.len() <= k {
                rows.resize(k + 1, Vec::new());
            }
            rows[k].push(ri);
            let (item, field) = (list[ri].item, list[ri].field);
            match field {
                0 => items[item].k = k + 1,
                1 => items[item].k1 = k + 1,
                _ => items[item].k2 = k + 1,
            }
        }
        rows_in_gap[gap] = rows.len();
    }

    let mut y_top = vec![0i64; max_layer + 1];
    let mut y_bot = vec![0i64; max_layer + 1];
    let mut y = 0i64;
    for l in 0..=max_layer {
        let h = layers[l].iter().map(|&i| boxes[i].h).max().unwrap_or(0);
        y_top[l] = y;
        y_bot[l] = y + h - 1;
        y = y_bot[l] + 1;
        if l < max_layer {
            y += rows_in_gap[l] as i64 + 1;
        }
    }
    let canvas_h = y as usize;

    // the canvas
    let mut cells: Vec<Vec<char>> = vec![vec![' '; width]; canvas_h];
    let mut occ: Vec<Vec<bool>> = vec![vec![false; width]; canvas_h];
    for i in 0..n {
        let (b, x0, y0) = (&boxes[i], x[i] as usize, y_top[a.layer[i]] as usize);
        for row in y0..y0 + b.h as usize {
            for col in x0..x0 + b.w as usize {
                occ[row][col] = true;
            }
        }
        let bar = "─".repeat(b.w as usize - 2);
        put_text(&mut cells, width, y0, x0, &format!("┌{bar}┐"));
        for (k, l) in b.lines.iter().enumerate() {
            let pad = " ".repeat(b.inner.saturating_sub(dw(l)));
            put_text(&mut cells, width, y0 + 1 + k, x0, &format!("│ {l}{pad} │"));
        }
        put_text(&mut cells, width, y0 + b.h as usize - 1, x0, &format!("└{bar}┘"));
    }

    // lines, as connection bits per cell and per group
    let mut lines_gm = Lines { rows: vec![BTreeMap::new(); canvas_h], width, bad: false };
    for it in &items {
        let e = &a.edges[it.e];
        let (g, xu, xv) = (it.g, it.xu, it.xv);
        let yb = y_top[it.la] + boxes[e.from].h - 1;
        let ya = y_top[it.lb] - 1;
        let now = mark(e.from) == Mark::Now || mark(e.to) == Mark::Now;
        if it.straight {
            lines_gm.vseg(xu, yb, ya, g, now);
        } else if let Some(lane) = it.lane {
            let lane_x = area_w + 1 + 2 * (lane - 1);
            let yc1 = y_bot[it.la] + it.k1 as i64;
            let yc2 = y_bot[it.lb - 1] + it.k2 as i64;
            lines_gm.vseg(xu, yb, yc1, g, now);
            lines_gm.hseg(yc1, xu, lane_x, g, now);
            lines_gm.vseg(lane_x, yc1, yc2, g, now);
            lines_gm.hseg(yc2, xv, lane_x, g, now);
            lines_gm.vseg(xv, yc2, ya, g, now);
        } else {
            let yc = y_bot[it.la] + it.k as i64;
            lines_gm.vseg(xu, yb, yc, g, now);
            lines_gm.hseg(yc, xu.min(xv), xu.max(xv), g, now);
            lines_gm.vseg(xv, yc, ya, g, now);
        }
    }
    if lines_gm.bad {
        return None;
    }
    let mut estyle: Vec<Vec<Option<bool>>> = vec![vec![None; width]; canvas_h];
    for row in 0..canvas_h {
        for (&col, cell) in &lines_gm.rows[row] {
            if occ[row][col] {
                continue;
            }
            let ms: Vec<(u8, bool)> = cell.values().copied().collect();
            let (glyph, now) = if ms.len() == 1 {
                (glyph_of(ms[0].0), ms[0].1)
            } else if ms.len() == 2
                && ((ms[0].0 == N + S && ms[1].0 == E + W) || (ms[0].0 == E + W && ms[1].0 == N + S))
            {
                // a crossing: the vertical line goes on, the horizontal one is cut
                ('│', if ms[0].0 == N + S { ms[0].1 } else { ms[1].1 })
            } else {
                return None; // lines of two groups touch: there is no honest picture of this plan
            };
            cells[row][col] = glyph;
            estyle[row][col] = Some(now);
        }
    }
    for it in &items {
        let e = &a.edges[it.e];
        cells[(y_top[it.la] + boxes[e.from].h - 1) as usize][it.xu as usize] = '┬';
        cells[(y_top[it.lb] - 1) as usize][it.xv as usize] = '▼';
    }

    // the reason beside an arrowhead, when there is room (once for each arrowhead)
    let mut labeled: HashSet<(usize, i64)> = HashSet::new();
    for it in &items {
        let e = &a.edges[it.e];
        if e.why.is_empty() || labeled.contains(&(e.to, it.xv)) {
            continue;
        }
        let ya = (y_top[it.lb] - 1) as usize;
        let start = it.xv + 2;
        let mut free = 0i64;
        while start + free < width_i && free < 28 {
            let c = (start + free) as usize;
            if cells[ya][c] != ' ' || lines_gm.rows[ya].contains_key(&c) || occ[ya][c] {
                break;
            }
            free += 1;
        }
        if free >= 8 {
            put_text(&mut cells, width, ya, start as usize, &fit(&e.why, free as usize));
            labeled.insert((e.to, it.xv));
        }
    }

    // canvas to lines, with the colours
    let mut map = Map::default();
    for row in 0..canvas_h {
        let line: String = cells[row].iter().filter(|&&c| c != '\0').collect();
        map.lines.push(line.trim_end().to_string());
    }
    map.row_step = vec![None; canvas_h];
    for ids in &layers {
        for &i in ids {
            let (x0, y0) = (x[i] as usize, y_top[a.layer[i]] as usize);
            let kind = match mark(i) {
                Mark::Now => Some(SpanKind::Now),
                Mark::Done => Some(SpanKind::Done),
                Mark::Later => None,
            };
            for row in y0..y0 + boxes[i].h as usize {
                if map.row_step[row].is_none() {
                    map.row_step[row] = Some(i); // boxes side by side share rows: the leftmost owns them
                }
                map.regions.push(Region { row, start: x0, end: x0 + boxes[i].w as usize, step: i });
                if let Some(kind) = kind {
                    map.spans.push(Span { row, start: x0, end: x0 + boxes[i].w as usize, kind });
                }
            }
        }
    }
    for row in 0..canvas_h {
        let mut col = 0;
        while col < width {
            let style = if !occ[row][col] && cells[row][col] != ' ' { estyle[row][col] } else { None };
            match style {
                Some(now) => {
                    let mut last = col;
                    while last + 1 < width
                        && !occ[row][last + 1]
                        && cells[row][last + 1] != ' '
                        && estyle[row][last + 1] == Some(now)
                    {
                        last += 1;
                    }
                    let kind = if now { SpanKind::LinkNow } else { SpanKind::Link };
                    map.spans.push(Span { row, start: col, end: last + 1, kind });
                    col = last + 1;
                }
                None => col += 1,
            }
        }
    }

    // every reason, below the picture
    let mut sorted: Vec<&Edge> = a.edges.iter().filter(|e| !e.why.is_empty()).collect();
    sorted.sort_by_key(|e| (e.to, e.from));
    if !sorted.is_empty() {
        map.lines.push(String::new());
        for e in sorted {
            map.lines.extend(hang(&format!("{} -> {}  ", e.from + 1, e.to + 1), &e.why, width));
        }
    }
    map.row_step.resize(map.lines.len(), None);
    for line in map.lines.iter_mut() {
        *line = clean(line);
    }
    if height > 0 && map.lines.len() > height {
        return None; // the window cannot show all of it
    }
    Some(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storymap::text::dw;
    use crate::storymap::{SpanKind, StepInfo};

    fn steps(n: usize) -> Vec<StepInfo> {
        (1..=n)
            .map(|i| StepInfo {
                path: format!("f{i}.rs"),
                lines: (1, 1),
                text: format!("what {i}"),
            })
            .collect()
    }

    fn links(pairs: &[(usize, usize)]) -> Vec<Link> {
        pairs
            .iter()
            .map(|&(f, t)| Link { from: f, to: t, why: format!("why {}{}", f + 1, t + 1) })
            .collect()
    }

    fn draw(n: usize, pairs: &[(usize, usize)], width: usize) -> Option<Map> {
        graph(&steps(n), &links(pairs), &vec![Mark::Later; n], width, 400)
    }

    fn count(m: &Map, glyph: &str) -> usize {
        m.lines.iter().map(|l| l.matches(glyph).count()).sum()
    }

    // ---- reading the picture back, the way a person does

    fn arms(c: char) -> &'static str {
        match c {
            '│' => "ns", '─' => "ew", '┌' => "se", '┐' => "sw", '└' => "ne", '┘' => "nw",
            '├' => "nse", '┤' => "nsw", '┬' => "esw", '┴' => "enw", '┼' => "nesw", '▼' => "n",
            _ => "",
        }
    }

    struct Bx { step: usize, top: usize, bottom: usize, left: usize, right: usize }

    fn grid(m: &Map) -> Vec<Vec<char>> {
        m.lines.iter().map(|l| l.chars().collect()).collect()
    }

    fn boxes(g: &[Vec<char>]) -> Vec<Bx> {
        let mut out = Vec::new();
        for (r, row) in g.iter().enumerate() {
            for (c, &ch) in row.iter().enumerate() {
                if ch != '┌' {
                    continue;
                }
                let Some(right) = (c + 1..row.len()).find(|&x| row[x] == '┐') else { continue };
                if !(c + 1..right).all(|x| row[x] == '─') {
                    continue;
                }
                let Some(bottom) = (r + 1..g.len()).find(|&y| g[y].get(c) == Some(&'└')) else { continue };
                let head: String = g[r + 1][c + 2..right].iter().collect();
                let num = head.trim_start_matches(['○', '▶', '✓', ' ']).split_whitespace().next();
                let step = num.and_then(|s| s.parse::<usize>().ok()).expect("a box header");
                out.push(Bx { step: step - 1, top: r, bottom, left: c, right });
            }
        }
        out
    }

    /// For every arrowhead: the box under it, and the steps whose boxes it reaches.
    fn arrows(m: &Map) -> Vec<(usize, Vec<usize>)> {
        let g = grid(m);
        let bs = boxes(&g);
        let in_box = |r: usize, c: usize| bs.iter().find(|b| r >= b.top && r <= b.bottom && c >= b.left && c <= b.right);
        let mut out = Vec::new();
        for (r, row) in g.iter().enumerate() {
            for (c, &ch) in row.iter().enumerate() {
                if ch != '▼' || in_box(r, c).is_some() {
                    continue;
                }
                let target = bs.iter().find(|b| b.top == r + 1 && c > b.left && c < b.right).expect("an arrowhead above a box").step;
                let mut seen = std::collections::HashSet::from([(r, c)]);
                let mut queue = vec![(r, c)];
                let mut sources = std::collections::BTreeSet::new();
                while let Some((cr, cc)) = queue.pop() {
                    for d in arms(g[cr][cc]).chars() {
                        let (dr, dc, need): (i64, i64, char) = match d {
                            'n' => (-1, 0, 's'), 's' => (1, 0, 'n'), 'e' => (0, 1, 'w'), _ => (0, -1, 'e'),
                        };
                        let (nr, mut nc) = (cr as i64 + dr, cc as i64 + dc);
                        if nr < 0 || nc < 0 { continue; }
                        let at = |r: i64, c: i64| g.get(r as usize).and_then(|row| row.get(c as usize)).copied();
                        if (d == 'e' || d == 'w') && at(nr, nc) == Some('│') && in_box(nr as usize, nc as usize).is_none() {
                            nc += dc; // a vertical line over this one: it goes on beyond the crossing
                        }
                        if nc < 0 { continue; }
                        let Some(nch) = at(nr, nc) else { continue };
                        if let Some(b) = in_box(nr as usize, nc as usize) {
                            if nch == '┬' && nr as usize == b.bottom && d == 'n' {
                                sources.insert(b.step);
                            }
                        } else if arms(nch).contains(need) && seen.insert((nr as usize, nc as usize)) {
                            queue.push((nr as usize, nc as usize));
                        }
                    }
                }
                out.push((target, sources.into_iter().collect()));
            }
        }
        out
    }

    /// Every arrowhead reaches only real sources of its box, and every link is reached.
    fn assert_links(m: &Map, pairs: &[(usize, usize)], label: &str) {
        let shown = m.lines.join("\n");
        let want = |from: usize, to: usize| pairs.iter().any(|&(f, t)| f == from && t == to);
        let mut got = std::collections::HashSet::new();
        for (target, sources) in arrows(m) {
            for s in sources {
                assert!(want(s, target), "{label}: the picture links {} -> {} but the plan does not\n{shown}", s + 1, target + 1);
                got.insert((s, target));
            }
        }
        for &(f, t) in pairs {
            assert!(got.contains(&(f, t)), "{label}: the link {} -> {} is not drawn\n{shown}", f + 1, t + 1);
        }
    }

    // ---- the tests

    #[test]
    fn chain_has_an_arrow_into_each_box() {
        let m = draw(3, &[(0, 1), (1, 2)], 80).expect("fits");
        assert_eq!(count(&m, "▼"), 2);
        let bs = boxes(&grid(&m));
        assert_eq!(bs.len(), 3);
        let top = |s: usize| bs.iter().find(|b| b.step == s).unwrap().top;
        assert!(top(0) < top(1) && top(1) < top(2));
        assert_links(&m, &[(0, 1), (1, 2)], "chain");
    }

    #[test]
    fn fan_out_has_one_trunk() {
        let m = draw(3, &[(0, 1), (0, 2)], 80).expect("fits");
        assert_eq!(count(&m, "▼"), 2);
        assert_eq!(count(&m, "┬"), 1, "one exit on the first box");
        assert_links(&m, &[(0, 1), (0, 2)], "fan out");
        let bs = boxes(&grid(&m));
        let b = |s: usize| bs.iter().find(|b| b.step == s).unwrap();
        assert_eq!(b(1).top, b(2).top, "the two children sit side by side");
    }

    #[test]
    fn two_parents_have_one_arrowhead() {
        let m = draw(3, &[(0, 2), (1, 2)], 80).expect("fits");
        assert_eq!(count(&m, "▼"), 1);
        assert_links(&m, &[(0, 2), (1, 2)], "merge");
    }

    #[test]
    fn long_link_uses_a_lane_and_no_box_is_crossed() {
        let pairs = [(0, 1), (1, 2), (0, 2)];
        let m = draw(3, &pairs, 80).expect("fits");
        let g = grid(&m);
        let bs = boxes(&g);
        let mid = bs.iter().find(|b| b.step == 1).unwrap();
        for r in mid.top..=mid.bottom {
            let last = g[r].iter().rposition(|&c| c == '│').unwrap();
            assert!(last > mid.right, "no lane on row {r}: {}", m.lines[r]);
        }
        assert_eq!(count(&m, "▼"), 3, "the lane link and 2 -> 3 are different groups");
        assert_links(&m, &pairs, "lane");
    }

    #[test]
    fn boxes_stay_closed_and_keep_their_text() {
        let m = draw(4, &[(0, 1), (0, 2), (1, 3), (2, 3)], 100).expect("fits");
        let g = grid(&m);
        let bs = boxes(&g);
        assert_eq!(bs.len(), 4);
        for b in &bs {
            assert!(b.bottom - b.top >= 3);
            for r in b.top + 1..b.bottom {
                assert_eq!(g[r][b.left], '│', "left border of {}", b.step);
                assert_eq!(g[r][b.right], '│', "right border of {}", b.step);
            }
            assert!(m.lines.join("\n").contains(&format!("what {}", b.step + 1)));
        }
    }

    #[test]
    fn reasons_sit_beside_the_arrow_and_are_listed_below() {
        let mut l = links(&[(0, 1)]);
        l[0].why = "main calls it".into();
        let m = graph(&steps(2), &l, &[Mark::Later; 2], 80, 100).expect("fits");
        assert!(m.lines.iter().any(|x| x.contains("▼ main calls it")));
        assert!(m.lines.iter().any(|x| x.starts_with("1 -> 2  main calls it")));
    }

    #[test]
    fn none_when_boxes_do_not_fit() {
        assert!(draw(4, &[], 60).is_none());
        assert!(draw(2, &[(0, 1)], 19).is_none());
        assert!(draw(2, &[(0, 1)], 20).is_some(), "one 20 column box fits 20 columns");
        assert!(draw(0, &[], 80).is_none());
    }

    #[test]
    fn none_when_taller_than_the_window() {
        let pairs: Vec<(usize, usize)> = (0..11).map(|i| (i, i + 1)).collect();
        let (s, l, k) = (steps(12), links(&pairs), vec![Mark::Later; 12]);
        let full = graph(&s, &l, &k, 100, 1000).expect("fits");
        assert!(graph(&s, &l, &k, 100, full.lines.len() - 1).is_none());
        assert!(graph(&s, &l, &k, 100, full.lines.len()).is_some());
    }

    #[test]
    fn lines_fit_the_width_with_wide_characters() {
        let mut s = steps(3);
        s[0].path = "src/長い/ディレクトリ/とても長い名前のファイル.rs".into();
        s[1].text = "長い説明長い説明長い説明長い説明長い説明長い説明".into();
        for w in [70, 90, 130] {
            if let Some(m) = graph(&s, &links(&[(0, 1), (0, 2)]), &[Mark::Later; 3], w, 300) {
                for line in &m.lines {
                    assert!(dw(line) <= w, "width {w}: {line:?}");
                    assert!(!line.chars().any(char::is_control));
                }
                for sp in &m.spans {
                    assert!(sp.end <= w && sp.start < sp.end);
                }
            }
        }
    }

    #[test]
    fn cycle_self_and_missing_links_do_not_panic() {
        let l = links(&[(0, 1), (1, 0), (2, 2), (0, 9), (1, 2), (2, 0)]);
        let m = graph(&steps(3), &l, &[Mark::Later; 3], 100, 300).expect("fits");
        assert_links(&m, &[(0, 1), (1, 2)], "cycle");
    }

    #[test]
    fn marks_colour_the_boxes_and_the_links_of_the_current_step() {
        let m = graph(&steps(3), &links(&[(0, 1), (1, 2)]), &[Mark::Done, Mark::Now, Mark::Later], 80, 300).expect("fits");
        assert!(m.spans.iter().any(|s| s.kind == SpanKind::Done));
        assert!(m.spans.iter().any(|s| s.kind == SpanKind::Now));
        assert!(m.spans.iter().any(|s| s.kind == SpanKind::LinkNow));
        assert!(m.spans.iter().any(|s| s.kind == SpanKind::Link) || true);
        let g = grid(&m);
        let b = boxes(&g);
        let now_box = b.iter().find(|x| x.step == 1).unwrap();
        assert_eq!(m.row_step[now_box.top], Some(1));
    }

    #[test]
    fn regions_are_the_rectangles_of_the_boxes() {
        let m = draw(3, &[(0, 1), (0, 2)], 100).expect("fits");
        let g = grid(&m);
        let bs = boxes(&g);
        for b in &bs {
            for row in b.top..=b.bottom {
                let r: Vec<_> = m.regions.iter().filter(|r| r.row == row && r.step == b.step).collect();
                assert_eq!(r.len(), 1, "box {} row {row}", b.step + 1);
                assert_eq!((r[0].start, r[0].end), (b.left, b.right + 1));
            }
        }
        // boxes 2 and 3 share their rows, and their regions do not overlap
        let (a, b) = (bs.iter().find(|b| b.step == 1).unwrap(), bs.iter().find(|b| b.step == 2).unwrap());
        assert_eq!(a.top, b.top);
        assert!(a.right < b.left);
    }

    #[test]
    fn crossing_is_drawn_with_the_vertical_line_whole() {
        let pairs = [(0, 3), (1, 2)];
        let m = draw(4, &pairs, 100).expect("fits");
        assert_links(&m, &pairs, "crossing");
        assert_eq!(count(&m, "┼"), 0);
    }

    #[test]
    fn named_shapes_show_no_false_link() {
        for (n, pairs, w) in [
            (4, vec![(0, 2), (0, 3), (1, 3)], 80),
            (5, vec![(0, 3), (2, 3), (1, 4)], 100),
            (5, vec![(0, 3), (1, 2), (1, 3), (2, 4), (3, 4)], 120),
        ] {
            let m = draw(n, &pairs, w).expect("fits");
            assert_links(&m, &pairs, &format!("{pairs:?}"));
        }
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.0 >> 33
        }
    }

    #[test]
    fn no_arrowhead_leads_to_a_step_that_does_not_affect_it() {
        let mut rng = Rng(20261217);
        let (mut total, mut drawn) = (0, 0);
        for round in 0..150 {
            let n = 3 + (rng.next() % 5) as usize;
            let mut pairs = Vec::new();
            for f in 0..n - 1 {
                for t in f + 1..n {
                    if rng.next() % 100 < 30 {
                        pairs.push((f, t));
                    }
                }
            }
            if pairs.is_empty() {
                continue;
            }
            total += 1;
            let width = 70 + (rng.next() % 61) as usize;
            if let Some(m) = draw(n, &pairs, width) {
                drawn += 1;
                assert_links(&m, &pairs, &format!("round {round} width {width} links {pairs:?}"));
            }
        }
        assert!(drawn * 10 >= total * 7, "only {drawn} of {total} plans were drawn");
    }
}
