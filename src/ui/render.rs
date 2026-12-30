//! Draw the view with ratatui.

use crate::blockview::Row;
use crate::config::Icons;
use crate::nav::FileRole;
use crate::notes::sanitize;
use crate::syntax::{Kind, LineColors, Run};
use crate::ui::colors::FileColors;
use crate::ui::state::{Focus, HitMap, Look, PanelAction, RowHit, RowPlay, Side, State};
use crate::ui::view::{BlockView, FileView};
use crate::unidiff::FileStatus;
use crate::worddiff::WordOp;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use std::time::Instant;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Smallest window we draw the full view in.
pub const MIN_W: u16 = 60;
pub const MIN_H: u16 = 12;

const DIM: Color = Color::DarkGray;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub truecolor: bool,
    pub icons: Icons,
    /// Draw syntax colors: true color terminal and allowed by the config.
    pub syntax: bool,
}

/// Strong tints for the words that changed, when the code has syntax colors.
const INS_BG: Color = Color::Rgb(36, 96, 56);
const DEL_BG: Color = Color::Rgb(118, 42, 48);

fn kind_rgb(k: Kind) -> (u8, u8, u8) {
    match k {
        Kind::Keyword => (198, 120, 221),
        Kind::String => (152, 195, 121),
        Kind::Comment => (110, 118, 129),
        Kind::Function => (97, 175, 239),
        Kind::Type => (229, 192, 123),
        Kind::Number => (209, 154, 102),
        Kind::Property => (86, 182, 194),
        Kind::Punct => (150, 156, 168),
    }
}

/// The syntax color for a kind. Context rows get it at 75% brightness.
fn kind_color(k: Kind, dim: bool) -> Color {
    let (r, g, b) = kind_rgb(k);
    if dim {
        let s = |c: u8| (u16::from(c) * 3 / 4) as u8;
        Color::Rgb(s(r), s(g), s(b))
    } else {
        Color::Rgb(r, g, b)
    }
}

impl Theme {
    pub fn detect(icons: Icons, syntax: bool) -> Theme {
        let ct = std::env::var("COLORTERM").unwrap_or_default();
        let truecolor = ct == "truecolor" || ct == "24bit";
        Theme {
            truecolor,
            icons,
            syntax: syntax && truecolor,
        }
    }

    fn note_marker(&self) -> &'static str {
        match self.icons {
            Icons::Plain => "*",
            Icons::Nerd => "\u{f075}",
        }
    }

    fn add_bg(&self) -> Option<Color> {
        self.truecolor.then_some(Color::Rgb(20, 54, 34))
    }

    fn del_bg(&self) -> Option<Color> {
        self.truecolor.then_some(Color::Rgb(66, 28, 32))
    }

    /// "Defined here": the file or place where a name is created.
    fn defined_color(&self) -> Color {
        if self.truecolor {
            Color::Rgb(198, 120, 221)
        } else {
            Color::Magenta
        }
    }

    /// "Used here": a file or place that uses a name.
    fn used_color(&self) -> Color {
        if self.truecolor {
            Color::Rgb(209, 154, 102)
        } else {
            Color::Yellow
        }
    }

    /// Soft tint for a line that was changed in place.
    fn chg_bg(&self) -> Option<Color> {
        self.truecolor.then_some(Color::Rgb(54, 48, 22))
    }

    /// Unchanged code: readable, but softer than the changes.
    fn ctx_fg(&self) -> Color {
        if self.truecolor {
            Color::Rgb(150, 156, 168)
        } else {
            Color::Gray
        }
    }
}

/// Widest the note card gets, so its lines stay easy to read.
const CARD_MAX: usize = 80;
/// Card width when it sits beside the code.
const SIDE_CARD: usize = 56;
/// Code needs at least this many columns before the card moves beside it.
const SIDE_CODE_MIN: usize = 90;
/// The "Why" text wraps at this width.
const WHY_MAX: usize = 80;
/// The "Why" text shows at most this many lines.
const WHY_LINES: usize = 3;

fn style(fg: Color, bg: Option<Color>) -> Style {
    let s = Style::default().fg(fg);
    match bg {
        Some(b) => s.bg(b),
        None => s,
    }
}

/// Text from the diff or notes, safe to print: tabs expanded, no control codes.
pub(crate) fn show(s: &str) -> String {
    sanitize(&s.replace('\t', "    "))
}

fn lerp(a: u8, b: u8, p: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * p).round() as u8
}

/// The fade-in style for a changed value: grey to green as `p` goes 0 to 1.
fn fade(p: f32, theme: &Theme) -> Style {
    let fg = if theme.truecolor {
        Color::Rgb(lerp(110, 90, p), lerp(110, 230, p), lerp(110, 130, p))
    } else if p < 0.5 {
        DIM
    } else {
        Color::Green
    };
    Style::default().fg(fg).add_modifier(Modifier::BOLD)
}

/// A line that stops at `left` chars.
struct Builder {
    spans: Vec<Span<'static>>,
    left: usize,
}

impl Builder {
    fn new(width: usize) -> Builder {
        Builder {
            spans: Vec::new(),
            left: width,
        }
    }

    fn push(&mut self, text: &str, style: Style) {
        if self.left == 0 || text.is_empty() {
            return;
        }
        let mut t = String::new();
        for c in text.chars() {
            let cw = c.width().unwrap_or(0);
            if cw > self.left {
                break;
            }
            self.left -= cw;
            t.push(c);
        }
        if !t.is_empty() {
            self.spans.push(Span::styled(t, style));
        }
    }

    /// Fill the rest of the line with spaces in `bg`, if there is one.
    fn finish(mut self, bg: Option<Color>) -> Line<'static> {
        if let Some(bg) = bg {
            let pad = " ".repeat(self.left);
            self.spans.push(Span::styled(pad, Style::default().bg(bg)));
        }
        Line::from(self.spans)
    }
}

pub(crate) fn cols(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// The first `max` screen columns of `s`.
fn clip(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let cw = c.width().unwrap_or(0);
        if used + cw > max {
            break;
        }
        used += cw;
        out.push(c);
    }
    out
}

/// The last `max` screen columns of `s`.
fn clip_tail(s: &str, max: usize) -> String {
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0;
    for c in s.chars().rev() {
        let cw = c.width().unwrap_or(0);
        if used + cw > max {
            break;
        }
        used += cw;
        kept.push(c);
    }
    kept.into_iter().rev().collect()
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(2);
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let mut rest: &str = word;
        // A word wider than the line is cut into pieces that fit.
        while cols(rest) > width {
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            let piece = clip(rest, width);
            rest = &rest[piece.len()..];
            lines.push(piece);
        }
        let need = cols(&cur) + usize::from(!cur.is_empty()) + cols(rest);
        if need > width && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(rest);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

#[derive(Clone, Copy)]
struct RowCtx<'a> {
    theme: Theme,
    side: Side,
    classic: bool,
    progress: Option<f32>,
    colors: Option<&'a FileColors>,
    /// Play is typing this row: this many characters are done.
    typing: Option<usize>,
}

impl RowCtx<'_> {
    /// The colors of one side, if syntax colors are on and ready for it.
    fn side_colors(&self, old: bool) -> Option<&LineColors> {
        if !self.theme.syntax {
            return None;
        }
        let c = self.colors?;
        if old { c.old.as_ref() } else { c.new.as_ref() }
    }

    /// Runs for one line: `None` means draw as before (no syntax colors).
    fn runs(&self, old: bool, no: Option<u32>) -> Option<&[Run]> {
        let side = self.side_colors(old)?;
        Some(
            no.and_then(|n| side.get(&n))
                .map_or(&[][..], |v| v.as_slice()),
        )
    }
}

/// Push `raw`, which starts at byte `offset` of its source line, split at
/// the syntax runs. Each piece keeps `base` but takes its run's color.
/// Text with no run keeps `base`'s own color.
fn push_code(b: &mut Builder, raw: &str, offset: usize, runs: &[Run], base: Style, dim: bool) {
    let end = offset + raw.len();
    let mut cuts = vec![offset, end];
    for r in runs {
        for x in [r.start, r.end] {
            if x > offset && x < end {
                cuts.push(x);
            }
        }
    }
    cuts.sort_unstable();
    cuts.dedup();
    for w in cuts.windows(2) {
        let (s, e) = (w[0], w[1]);
        let (Some(piece), true) = (raw.get(s - offset..e - offset), e > s) else {
            continue;
        };
        let kind = runs
            .iter()
            .find(|r| r.start <= s && e <= r.end)
            .map(|r| r.kind);
        let st = match kind {
            Some(k) => {
                let st = base.fg(kind_color(k, dim));
                if k == Kind::Comment {
                    st.add_modifier(Modifier::ITALIC)
                } else {
                    st
                }
            }
            None => base,
        };
        b.push(&show(piece), st);
    }
}

fn lerp_rgb(a: Option<Color>, b: Color, p: f32) -> Color {
    match (a, b) {
        (Some(Color::Rgb(r1, g1, b1)), Color::Rgb(r2, g2, b2)) => {
            Color::Rgb(lerp(r1, r2, p), lerp(g1, g2, p), lerp(b1, b2, p))
        }
        _ => b,
    }
}

fn gutter(b: &mut Builder, no: Option<u32>, marker: char, marker_fg: Color, bg: Option<Color>) {
    let n = no.map_or_else(|| "    ".to_string(), |n| format!("{n:>4}"));
    b.push(&format!("{n} "), style(DIM, bg));
    b.push(
        &marker.to_string(),
        style(marker_fg, bg).add_modifier(Modifier::BOLD),
    );
    b.push(" ", style(DIM, bg));
}

/// The first `n` chars of `s`.
fn first_chars(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

fn cursor(b: &mut Builder) {
    b.push("█", style(Color::Yellow, None));
}

/// A row in the middle of being typed by Play: `n` characters done.
fn typing_line(row: &Row, cx: &RowCtx, n: usize, width: usize) -> Line<'static> {
    let mut b = Builder::new(width);
    let theme = &cx.theme;
    match row {
        Row::Added { new_no, text } => {
            let bg = theme.add_bg();
            gutter(&mut b, *new_no, '+', Color::Green, bg);
            b.push(&show(first_chars(text, n)), style(Color::Green, bg));
            cursor(&mut b);
            b.finish(bg)
        }
        Row::Removed { old_no, text } => {
            let bg = theme.del_bg();
            gutter(&mut b, *old_no, '-', Color::Red, bg);
            let keep = text.chars().count().saturating_sub(n);
            b.push(&show(first_chars(text, keep)), style(Color::Red, bg));
            cursor(&mut b);
            b.finish(bg)
        }
        Row::Changed {
            old_no,
            new_no,
            ops,
        } => {
            let bg = theme.chg_bg();
            gutter(&mut b, new_no.or(*old_no), '~', Color::Yellow, bg);
            let same = style(Color::Reset, bg);
            let mut budget = n;
            // Once the cursor is placed, the rest of the line is still old.
            let mut placed = false;
            for op in ops {
                match op {
                    WordOp::Same(t) => b.push(&show(t), same),
                    WordOp::Del(t) => {
                        let len = t.chars().count();
                        if placed {
                            b.push(&show(t), style(Color::Red, bg));
                        } else if budget >= len {
                            budget -= len;
                        } else {
                            b.push(&show(first_chars(t, len - budget)), style(Color::Red, bg));
                            cursor(&mut b);
                            budget = 0;
                            placed = true;
                        }
                    }
                    WordOp::Ins(t) => {
                        if placed {
                            continue;
                        }
                        let len = t.chars().count();
                        let st = style(Color::Green, theme.add_bg()).add_modifier(Modifier::BOLD);
                        if budget >= len {
                            b.push(&show(t), st);
                            budget -= len;
                        } else {
                            b.push(&show(first_chars(t, budget)), st);
                            cursor(&mut b);
                            budget = 0;
                            placed = true;
                        }
                    }
                }
            }
            b.finish(bg)
        }
        Row::Context { .. } => row_line(
            row,
            &RowCtx {
                typing: None,
                ..*cx
            },
            width,
        ),
    }
}

/// Columns taken by the line number, the marker and the space after it.
const GUTTER: u16 = 7;

/// What a code row is, for the mouse. `None` for slots (they hold no code)
/// and during Play.
fn row_meta(row: &Row, cx: &RowCtx, file: usize, playing: bool) -> Option<RowHit> {
    if playing {
        return None;
    }
    let slot = !cx.classic
        && matches!(
            (row, cx.side),
            (Row::Added { .. }, Side::Before) | (Row::Removed { .. }, Side::After)
        );
    if slot {
        return None;
    }
    let (old, line, text) = match row {
        Row::Context {
            old_no,
            new_no,
            text,
        } => (new_no.is_none(), new_no.or(*old_no), text.clone()),
        Row::Added { new_no, text } => (false, *new_no, text.clone()),
        Row::Removed { old_no, text } => (true, *old_no, text.clone()),
        Row::Changed {
            old_no,
            new_no,
            ops,
        } => {
            let before = cx.side == Side::Before;
            let text: String = ops
                .iter()
                .filter_map(|o| match (o, before) {
                    (WordOp::Same(t), _) | (WordOp::Del(t), true) | (WordOp::Ins(t), false) => {
                        Some(t.as_str())
                    }
                    _ => None,
                })
                .collect();
            (before, if before { *old_no } else { *new_no }, text)
        }
    };
    Some(RowHit {
        y: 0,
        x: 0,
        file,
        old,
        line: line?,
        text,
        runs: cx.runs(old, line).map(<[Run]>::to_vec).unwrap_or_default(),
    })
}

/// A clickable stretch of a panel line: line index, first and end column
/// inside the panel, and what a click does.
type Act = (usize, u16, u16, PanelAction);

/// The lines of the panel for the focused name, and what can be clicked.
/// The original definition comes first, never the place that was clicked.
fn panel_content(
    state: &State,
    theme: &Theme,
    name: &str,
    width: usize,
) -> (Vec<Line<'static>>, Vec<Act>) {
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut acts: Vec<Act> = Vec::new();
    let full = width as u16;
    let Some(sym) = state.symbols.get(name) else {
        lines.push(Line::from(Span::styled("Looking...", style(DIM, None))));
        return (lines, acts);
    };
    if sym.defs.len() > 1 {
        let text = format!(
            "‹ {} of {} ›",
            state.def_at.min(sym.defs.len() - 1) + 1,
            sym.defs.len()
        );
        let w = cols(&text) as u16;
        acts.push((lines.len(), 0, 2, PanelAction::Prev));
        acts.push((lines.len(), w.saturating_sub(2), w, PanelAction::Next));
        let mut b = Builder::new(width);
        b.push(&text, style(Color::Cyan, None).add_modifier(Modifier::BOLD));
        b.push("   , . to step", style(DIM, None));
        lines.push(b.finish(None));
    }
    match sym
        .defs
        .get(state.def_at.min(sym.defs.len().saturating_sub(1)))
    {
        Some(d) => {
            let mut b = Builder::new(width);
            b.push(
                "◆ DEFINED",
                style(theme.defined_color(), None).add_modifier(Modifier::BOLD),
            );
            b.push(
                &format!("  {}:{}", show(&d.path), d.first),
                Style::default(),
            );
            b.push(&format!("  ({})", show(&d.kind)), style(DIM, None));
            acts.push((
                lines.len(),
                0,
                full,
                PanelAction::Jump {
                    path: d.path.clone(),
                    line: d.first,
                },
            ));
            lines.push(b.finish(None));
            for (i, text) in d.lines.iter().enumerate() {
                let mut b = Builder::new(width);
                b.push(&format!("{:>4} ", d.first as usize + i), style(DIM, None));
                let runs = d.runs.get(i).map_or(&[][..], |r| r.as_slice());
                push_code(&mut b, text, 0, runs, Style::default(), false);
                lines.push(b.finish(None));
            }
            if d.more > 0 {
                acts.push((
                    lines.len(),
                    0,
                    full,
                    PanelAction::Jump {
                        path: d.path.clone(),
                        line: d.first,
                    },
                ));
                lines.push(Line::from(Span::styled(
                    format!("     {} more lines, click to open", d.more),
                    style(theme.defined_color(), None),
                )));
            }
        }
        None => lines.push(Line::from(Span::styled(
            "Defined outside this repo",
            style(DIM, None).add_modifier(Modifier::ITALIC),
        ))),
    }
    lines.push(Line::from(Span::styled(
        "─".repeat(width),
        style(DIM, None),
    )));
    let total = sym.uses.len() + sym.more_uses;
    let head = match total {
        0 => "→ NO USES FOUND".to_string(),
        1 => "→ USED IN 1 PLACE".to_string(),
        n => format!("→ USED IN {n} PLACES"),
    };
    lines.push(Line::from(Span::styled(
        head,
        style(theme.used_color(), None).add_modifier(Modifier::BOLD),
    )));
    for u in &sym.uses {
        let mut b = Builder::new(width);
        b.push(
            &format!("{}:{}", show(&u.path), u.line),
            style(theme.used_color(), None),
        );
        b.push("  ", Style::default());
        b.push(&show(&u.text), Style::default());
        if !state.view.files.iter().any(|f| f.path == u.path) {
            b.push("  outside this diff", style(DIM, None));
        }
        acts.push((
            lines.len(),
            0,
            full,
            PanelAction::Jump {
                path: u.path.clone(),
                line: u.line,
            },
        ));
        lines.push(b.finish(None));
    }
    if sym.more_uses > 0 {
        lines.push(Line::from(Span::styled(
            format!("+{} more", sym.more_uses),
            style(DIM, None),
        )));
    }
    (lines, acts)
}

/// The definition panel: on a wide screen it takes the note card's place,
/// on a narrow one it covers the bottom third of the diff.
fn draw_panel(state: &State, theme: &Theme, f: &mut Frame, pane: Rect, hits: &mut HitMap) {
    let Some(focus) = &state.symbol else {
        return;
    };
    if state.play.is_some() {
        return;
    }
    let beside = pane.width as usize >= SIDE_CODE_MIN + SIDE_CARD + 3;
    let rect = if beside {
        let w = ((SIDE_CARD + 3) as u16).min(pane.width);
        Rect::new(pane.x + pane.width - w, pane.y, w, pane.height)
    } else {
        let h = (pane.height / 3).max(8).min(pane.height);
        Rect::new(pane.x, pane.y + pane.height - h, pane.width, h)
    };
    if rect.width < 14 || rect.height < 4 {
        return;
    }
    let block = panel(show(&focus.name), true);
    let inner = block.inner(rect);
    let (lines, acts) = panel_content(state, theme, &focus.name, inner.width as usize);
    let max = lines.len().saturating_sub(inner.height as usize);
    state.panel_max.set(max);
    let scroll = state.panel_scroll.min(max);
    f.render_widget(Clear, rect);
    f.render_widget(block, rect);
    let shown: Vec<Line<'static>> = lines
        .into_iter()
        .skip(scroll)
        .take(inner.height as usize)
        .collect();
    f.render_widget(Paragraph::new(shown), inner);
    hits.panel = Some(rect);
    for (line, x0, x1, act) in acts {
        if line >= scroll && line - scroll < inner.height as usize && x1 > x0 {
            let r = Rect::new(inner.x + x0, inner.y + (line - scroll) as u16, x1 - x0, 1);
            hits.actions.push((r, act));
        }
    }
}

/// The file view: the whole file with line numbers and syntax colors, the
/// jumped-to line tinted. Returns the lines and, per line, its code row.
fn look_window(
    look: &Look,
    theme: &Theme,
    width: usize,
    height: usize,
) -> (Vec<Line<'static>>, Vec<Option<RowHit>>) {
    let start = look.scroll.min(look.lines.len().saturating_sub(1));
    let mut lines = Vec::new();
    let mut metas = Vec::new();
    for (i, text) in look.lines.iter().enumerate().skip(start).take(height) {
        let no = i as u32 + 1;
        let target = no == look.target;
        let marked = (look.target..=look.end).contains(&no);
        let bg = if marked { theme.chg_bg() } else { None };
        let runs = look.runs.get(&no).map_or(&[][..], |v| v.as_slice());
        let mut b = Builder::new(width);
        gutter(
            &mut b,
            Some(no),
            if target { '▶' } else { ' ' },
            Color::Yellow,
            bg,
        );
        let painted = if theme.syntax { runs } else { &[] };
        push_code(&mut b, text, 0, painted, style(Color::Reset, bg), false);
        lines.push(b.finish(bg));
        metas.push(Some(RowHit {
            y: 0,
            x: 0,
            file: 0,
            old: false,
            line: no,
            text: text.clone(),
            runs: runs.to_vec(),
        }));
    }
    (lines, metas)
}

/// Underline the hovered name when it has a definition or a use.
fn underline_hovered(state: &State, f: &mut Frame) {
    let Some(hit) = state.hovered_name() else {
        return;
    };
    let resolved = state
        .symbols
        .get(&hit.name)
        .is_some_and(|s| !s.defs.is_empty() || !s.uses.is_empty());
    if !resolved {
        return;
    }
    let buf = f.buffer_mut();
    for x in hit.x0..hit.x1 {
        if let Some(cell) = buf.cell_mut((x, hit.y)) {
            cell.modifier.insert(Modifier::UNDERLINED);
        }
    }
}

fn row_line(row: &Row, cx: &RowCtx, width: usize) -> Line<'static> {
    if let Some(n) = cx.typing {
        return typing_line(row, cx, n, width);
    }
    let mut b = Builder::new(width);
    let theme = &cx.theme;
    match row {
        Row::Context {
            old_no,
            new_no,
            text,
        } => {
            gutter(&mut b, new_no.or(*old_no), ' ', DIM, None);
            let base = style(theme.ctx_fg(), None);
            match cx.runs(new_no.is_none(), new_no.or(*old_no)) {
                Some(runs) => push_code(&mut b, text, 0, runs, base, true),
                None => b.push(&show(text), base),
            }
            b.finish(None)
        }
        Row::Added { new_no, text } => {
            if !cx.classic && cx.side == Side::Before {
                gutter(&mut b, None, ' ', DIM, None);
                b.push(
                    "╌╌╌ new line goes here ╌╌╌",
                    Style::default().fg(DIM).add_modifier(Modifier::ITALIC),
                );
                return b.finish(None);
            }
            let bg = theme.add_bg();
            gutter(&mut b, *new_no, '+', Color::Green, bg);
            // The sweep shows the first part of the line while flipping.
            let mut raw: &str = text;
            if let (Some(p), false) = (cx.progress, cx.classic) {
                let keep = (raw.chars().count() as f32 * p).ceil() as usize;
                let cut = raw.char_indices().nth(keep).map_or(raw.len(), |(i, _)| i);
                raw = &raw[..cut];
            }
            match cx.runs(false, *new_no) {
                Some(runs) => push_code(&mut b, raw, 0, runs, style(Color::Reset, bg), false),
                None => b.push(&show(raw), style(Color::Green, bg)),
            }
            b.finish(bg)
        }
        Row::Removed { old_no, text } => {
            // The After side shows only new code. A slim marker keeps the
            // place, so the lines below do not move when you flip.
            if !cx.classic && cx.side == Side::After {
                gutter(&mut b, None, ' ', DIM, None);
                b.push(
                    "╌╌╌ line removed here ╌╌╌",
                    Style::default().fg(DIM).add_modifier(Modifier::ITALIC),
                );
                return b.finish(None);
            }
            let bg = theme.del_bg();
            gutter(&mut b, *old_no, '-', Color::Red, bg);
            match cx.runs(true, *old_no) {
                Some(runs) => push_code(&mut b, text, 0, runs, style(Color::Reset, bg), false),
                None => b.push(&show(text), style(Color::Red, bg)),
            }
            b.finish(bg)
        }
        Row::Changed {
            old_no,
            new_no,
            ops,
        } => {
            let no = new_no.or(*old_no);
            // The whole row is tinted and its text is bright, so the eye
            // finds it among the context lines.
            let bg = theme.chg_bg();
            let same = if theme.truecolor {
                style(Color::Reset, bg)
            } else {
                Style::default().add_modifier(Modifier::BOLD)
            };
            gutter(&mut b, no, '~', Color::Yellow, bg);
            // Each side shows only its own code: old words on Before,
            // new words on After. Never both at once.
            let before = cx.side == Side::Before;
            let runs = cx.runs(before, if before { *old_no } else { *new_no });
            // Byte offset in the shown side's line, for the syntax runs.
            let mut at = 0usize;
            for op in ops {
                match (op, cx.side) {
                    (WordOp::Same(t), _) => {
                        match runs {
                            Some(r) => push_code(&mut b, t, at, r, same, false),
                            None => b.push(&show(t), same),
                        }
                        at += t.len();
                    }
                    (WordOp::Del(t), Side::Before) => {
                        match runs {
                            Some(r) => {
                                let st =
                                    style(Color::Reset, Some(DEL_BG)).add_modifier(Modifier::BOLD);
                                push_code(&mut b, t, at, r, st, false);
                            }
                            None => {
                                b.push(&show(t), style(Color::Red, bg).add_modifier(Modifier::BOLD))
                            }
                        }
                        at += t.len();
                    }
                    (WordOp::Del(_), Side::After) => {}
                    (WordOp::Ins(_), Side::Before) => {}
                    (WordOp::Ins(t), Side::After) => {
                        match runs {
                            Some(r) => {
                                let tint = match cx.progress {
                                    Some(p) => lerp_rgb(bg, INS_BG, p),
                                    None => INS_BG,
                                };
                                let st =
                                    style(Color::Reset, Some(tint)).add_modifier(Modifier::BOLD);
                                push_code(&mut b, t, at, r, st, false);
                            }
                            None => {
                                let st = match cx.progress {
                                    Some(p) => match bg {
                                        Some(c) => fade(p, theme).bg(c),
                                        None => fade(p, theme),
                                    },
                                    None => style(Color::Green, theme.add_bg())
                                        .add_modifier(Modifier::BOLD),
                                };
                                b.push(&show(t), st);
                            }
                        }
                        at += t.len();
                    }
                }
            }
            b.finish(bg)
        }
    }
}

/// The rounded "Why" card for a note.
fn card(block: &BlockView, width: usize, numbered: &[Option<usize>]) -> Vec<Line<'static>> {
    let Some(att) = &block.note else {
        return Vec::new();
    };
    let note = &att.note;
    let w = width.max(24);
    let inner = w - 4;
    let border = if att.stale {
        style(DIM, None)
    } else {
        style(Color::Cyan, None)
    };
    let title = if att.stale { "Why (stale)" } else { "Why" };

    let mut body: Vec<(String, Style)> = Vec::new();
    let text_style = if att.stale {
        style(DIM, None)
    } else {
        Style::default()
    };
    if let Some(r) = &note.reason {
        body.extend(wrap(&show(r), inner).into_iter().map(|l| (l, text_style)));
    }
    if let Some(wh) = &note.what {
        let lines = wrap(&format!("What: {}", show(wh)), inner);
        body.extend(lines.into_iter().map(|l| {
            let st = if l.starts_with("What:") {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                text_style
            };
            (l, st)
        }));
    }
    for (i, s) in note.see.iter().enumerate() {
        let tag = match numbered.get(i).copied().flatten() {
            Some(n) => format!("See [{n}]: {}", show(s)),
            None => format!("See: {}", show(s)),
        };
        body.extend(
            wrap(&tag, inner)
                .into_iter()
                .map(|l| (l, style(Color::Blue, None))),
        );
    }
    if body.is_empty() {
        body.push(("(no reason given)".into(), style(DIM, None)));
    }

    let mut out = Vec::new();
    let dashes = w.saturating_sub(title.chars().count() + 4);
    out.push(Line::from(vec![
        Span::styled("╭ ", border),
        Span::styled(title.to_string(), border.add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {}╮", "─".repeat(dashes)), border),
    ]));
    for (text, st) in body {
        let pad = inner.saturating_sub(cols(&text));
        out.push(Line::from(vec![
            Span::styled("│ ", border),
            Span::styled(text, st),
            Span::styled(format!("{} │", " ".repeat(pad)), border),
        ]));
    }
    out.push(Line::from(Span::styled(
        format!("╰{}╯", "─".repeat(w - 2)),
        border,
    )));
    out
}

fn changes_line(block: &BlockView, width: usize) -> Option<Line<'static>> {
    if block.summary.is_empty() {
        return None;
    }
    let mut b = Builder::new(width);
    b.push("Changes  ", style(DIM, None).add_modifier(Modifier::BOLD));
    for (i, s) in block.summary.iter().enumerate() {
        if i > 0 {
            b.push("   ", Style::default());
        }
        let fg = if s.starts_with('+') && !s.starts_with("+1 more") && s.contains("line") {
            Color::Green
        } else if s.starts_with('-') && s.contains("line") {
            Color::Red
        } else {
            Color::Yellow
        };
        b.push(&show(s), style(fg, None));
    }
    Some(b.finish(None))
}

/// The story card, drawn above the diff while Play runs.
fn play_card(state: &State, width: usize, now: Instant) -> Vec<Line<'static>> {
    let story = &state.view.story;
    let Some(at) = state.play.as_ref().map(|p| p.at) else {
        return Vec::new();
    };
    let Some(st) = story.get(at) else {
        return Vec::new();
    };
    let w = width.saturating_sub(2).clamp(10, 100);
    let mut out = Vec::new();
    let mut head = Builder::new(width);
    head.push(
        &format!("▶ Step {} of {}", at + 1, story.len()),
        style(Color::Cyan, None).add_modifier(Modifier::BOLD),
    );
    head.push(
        &format!(
            " · {}, lines {} to {}",
            show(&st.path),
            st.lines.0,
            st.lines.1
        ),
        style(Color::Cyan, None),
    );
    out.push(head.finish(None));
    for l in wrap(&show(&st.why), w) {
        out.push(Line::from(Span::raw(format!("  {l}"))));
    }
    if st.rows.is_empty() {
        let note = if state.look.is_none() && !state.waiting() {
            Some("  Cannot read this file.")
        } else {
            (!state.view.files.is_empty()).then_some("  Nothing changed on these lines.")
        };
        if let Some(note) = note {
            out.push(Line::from(Span::styled(
                note,
                style(DIM, None).add_modifier(Modifier::ITALIC),
            )));
        }
    }
    let done = state.step_done(now);
    if let (true, Some(what)) = (done, &st.what) {
        for (i, l) in wrap(&format!("What: {}", show(what)), w)
            .into_iter()
            .enumerate()
        {
            let st = if i == 0 {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            out.push(Line::from(Span::styled(format!("  {l}"), st)));
        }
    }
    if done && at + 1 == story.len() {
        out.push(Line::from(Span::styled(
            "  End of the story. esc to leave.",
            style(Color::Gray, None),
        )));
    }
    out.push(Line::from(Span::styled(
        "─".repeat(width.min(w + 2)),
        style(DIM, None),
    )));
    out
}

/// The "Notes not on this diff" strip, drawn above the scrolling diff.
fn orphan_lines(state: &State, width: usize) -> Vec<Line<'static>> {
    let orphans = &state.view.orphans;
    if orphans.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![Line::from(Span::styled(
        "Notes not on this diff",
        style(Color::Yellow, None).add_modifier(Modifier::BOLD),
    ))];
    for n in orphans.iter().take(3) {
        let mut b = Builder::new(width);
        b.push(
            &format!("  {}:{}  ", show(&n.file), n.line),
            style(DIM, None),
        );
        b.push(&show(n.reason.as_deref().unwrap_or("")), Style::default());
        lines.push(b.finish(None));
    }
    if orphans.len() > 3 {
        lines.push(Line::from(Span::styled(
            format!("  +{} more", orphans.len() - 3),
            style(DIM, None),
        )));
    }
    lines.push(Line::default());
    lines
}

/// Collects only the lines inside a window, so a huge block costs
/// time for the screen, not for the whole block.
struct Window {
    pos: usize,
    scroll: usize,
    height: usize,
    out: Vec<Line<'static>>,
    /// For each line in `out`: the code row it shows, if it is one.
    meta: Vec<Option<RowHit>>,
}

impl Window {
    fn new(scroll: usize, height: usize) -> Window {
        Window {
            pos: 0,
            scroll,
            height,
            out: Vec::new(),
            meta: Vec::new(),
        }
    }

    fn one(&mut self, line: Line<'static>) {
        if self.pos >= self.scroll && self.out.len() < self.height {
            self.out.push(line);
            self.meta.push(None);
        }
        self.pos += 1;
    }

    fn many(&mut self, n: usize, make: impl Fn(usize) -> (Line<'static>, Option<RowHit>)) {
        let end = self.pos + n;
        let (lo, hi) = (
            self.pos.max(self.scroll),
            end.min(self.scroll + self.height),
        );
        for i in lo..hi.max(lo) {
            let (line, meta) = make(i - self.pos);
            self.out.push(line);
            self.meta.push(meta);
        }
        self.pos = end;
    }
}

/// Lines of the whole selected file, cut to the window
/// `[scroll, scroll + height)`. Also the total number of lines, and the
/// line each block starts on.
fn diff_window(
    state: &State,
    theme: &Theme,
    width: usize,
    now: Instant,
    scroll: usize,
    height: usize,
) -> (Vec<Line<'static>>, usize, Vec<usize>, Vec<Option<RowHit>>) {
    let mut w = Window::new(scroll, height);
    let mut starts = Vec::new();
    let Some(file) = state.view.files.get(state.file) else {
        return (w.out, 0, starts, w.meta);
    };
    if file.blocks.is_empty() {
        let msg = if file.binary {
            "Binary file, no text to show."
        } else {
            match file.status {
                FileStatus::Added => "Empty new file.",
                FileStatus::Deleted => "Empty file deleted.",
                FileStatus::Renamed => "Renamed, no changes inside.",
                FileStatus::Modified => "No text changes (mode or permissions only).",
            }
        };
        w.one(Line::from(Span::styled(msg, style(DIM, None))));
    }
    let total = file.blocks.len();
    let notes_loaded = state.view.id.is_some();
    let playing = state.play.is_some();
    // On a wide screen the note sits beside the code, not above it.
    let beside = width >= SIDE_CODE_MIN + SIDE_CARD + 3;
    let code_w = if beside { width - SIDE_CARD - 3 } else { width };
    for (bi, block) in file.blocks.iter().enumerate() {
        starts.push(w.pos);
        let current = bi == state.block;
        let side = state.side(state.file, bi);
        let classic = !playing && state.classic(state.file, bi);
        let label = if playing {
            "story"
        } else if classic {
            "classic view · d to go back"
        } else if side == Side::Before {
            "showing before · space for after"
        } else {
            "showing after · space for before"
        };
        let mut head = Builder::new(code_w);
        head.push(if current { "▶ " } else { "  " }, style(Color::Cyan, None));
        head.push(
            &format!("block {} of {}   ", bi + 1, total),
            style(theme.ctx_fg(), None).add_modifier(Modifier::BOLD),
        );
        head.push(label, style(DIM, None));
        let head = head.finish(None);

        let numbered = if current {
            let mut n = 0;
            block
                .note
                .as_ref()
                .map(|a| {
                    a.note
                        .see
                        .iter()
                        .map(|s| {
                            state.locate(s).map(|_| {
                                n += 1;
                                n
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let card_w = if beside {
            SIDE_CARD
        } else {
            width.saturating_sub(2).min(CARD_MAX)
        };
        // During Play the story card replaces the notes.
        let mut note = if playing {
            Vec::new()
        } else {
            card(block, card_w, &numbered)
        };
        if note.is_empty() && notes_loaded && !playing {
            note.push(Line::from(Span::styled(
                "No note for this block.",
                style(theme.ctx_fg(), None).add_modifier(Modifier::ITALIC),
            )));
        }
        let changes = changes_line(block, code_w.saturating_sub(2)).map(|mut c| {
            c.spans.insert(0, Span::raw("  "));
            c
        });
        let progress = (current && !classic && side == Side::After && !playing)
            .then(|| state.flip_progress(now))
            .flatten();
        let cx = RowCtx {
            theme: *theme,
            side,
            classic,
            progress,
            colors: file.colors.as_ref(),
            typing: None,
        };
        // During Play each row shows its own state.
        let row_cx = |i: usize| -> RowCtx {
            let mut c = cx;
            if let Some(rp) = state.row_play(state.file, bi, i, now) {
                c.side = match rp {
                    RowPlay::Before => Side::Before,
                    RowPlay::After | RowPlay::Typing(_) => Side::After,
                };
                c.typing = match rp {
                    RowPlay::Typing(n) => Some(n),
                    _ => None,
                };
            }
            c
        };
        let rows = if classic {
            &block.classic_rows
        } else {
            &block.rows
        };

        if beside {
            // Line k of the block gets line k of the note on its right.
            let pair = |k: usize, left: Line<'static>| match note.get(k) {
                Some(n) => next_to(left, code_w, n.clone()),
                None => left,
            };
            w.one(pair(0, head));
            let first_row = if let Some(c) = changes {
                w.one(pair(1, c));
                2
            } else {
                1
            };
            w.many(rows.len(), |i| {
                let c = row_cx(i);
                (
                    pair(first_row + i, row_line(&rows[i], &c, code_w)),
                    row_meta(&rows[i], &c, state.file, playing),
                )
            });
            for n in note.iter().skip(first_row + rows.len()) {
                w.one(next_to(Line::default(), code_w, n.clone()));
            }
        } else {
            w.one(head);
            for mut l in note {
                l.spans.insert(0, Span::raw("  "));
                w.one(l);
            }
            if let Some(c) = changes {
                w.one(c);
            }
            w.many(rows.len(), |i| {
                let c = row_cx(i);
                (
                    row_line(&rows[i], &c, width),
                    row_meta(&rows[i], &c, state.file, playing),
                )
            });
        }
        w.one(Line::default());
    }
    (w.out, w.pos, starts, w.meta)
}

/// `left` padded to `left_w` columns, then `right` after a small gap.
fn next_to(mut left: Line<'static>, left_w: usize, right: Line<'static>) -> Line<'static> {
    let pad = left_w.saturating_sub(left.width()) + 3;
    left.spans.push(Span::raw(" ".repeat(pad)));
    left.spans.extend(right.spans);
    left
}

/// `s` if it fits in `room` columns, else `…` and its last columns.
/// The end of a path is the part that tells files apart.
fn fit_tail(s: &str, room: usize) -> String {
    if cols(s) <= room {
        return s.to_string();
    }
    if room == 0 {
        return String::new();
    }
    format!("…{}", clip_tail(s, room - 1))
}

/// A file in the list takes two lines: the file name with its counts, then
/// its folder, dim. Long folders lose their start, never their end.
fn file_lines(
    f: &FileView,
    selected: bool,
    theme: &Theme,
    width: usize,
    role: Option<&FileRole>,
) -> Vec<Line<'static>> {
    let path = show(&f.path);
    let (dir, name) = match path.rsplit_once('/') {
        Some((d, n)) => (format!("{d}/"), n.to_string()),
        None => ("./".to_string(), path.clone()),
    };
    // Roles for the focused name: `◆` defines it (purple), `→N` uses it (orange).
    let defines = role.is_some_and(|r| r.defines);
    let uses = role.map_or(0, |r| r.uses);
    let role_color = if defines {
        Some(theme.defined_color())
    } else if uses > 0 {
        Some(theme.used_color())
    } else {
        None
    };
    let counts = format!(" +{} -{}", f.added, f.removed);
    let before = if defines { "◆ " } else { "" };
    let use_mark = if uses > 0 {
        format!("→{uses} ")
    } else {
        String::new()
    };
    let mark = if f.has_note {
        format!(" {}", theme.note_marker())
    } else {
        String::new()
    };
    let room =
        width.saturating_sub(2 + cols(before) + cols(&use_mark) + cols(&counts) + cols(&mark));
    let name = fit_tail(&name, room);
    let pad = room.saturating_sub(cols(&name));
    let mut name_style = if selected {
        Style::default().add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    if let Some(c) = role_color {
        name_style = name_style.fg(c);
    }
    let mut b = Builder::new(width);
    b.push(if selected { "> " } else { "  " }, style(Color::Cyan, None));
    b.push(before, name_style);
    b.push(&name, name_style);
    b.push(&" ".repeat(pad), Style::default());
    if let Some(c) = role_color.filter(|_| uses > 0) {
        b.push(&format!(" {}", use_mark.trim_end()), style(c, None));
    }
    b.push(&format!(" +{}", f.added), style(Color::Green, None));
    b.push(&format!(" -{}", f.removed), style(Color::Red, None));
    b.push(&mark, style(Color::Cyan, None));

    let mut d = Builder::new(width);
    d.push("  ", Style::default());
    d.push(&fit_tail(&dir, width.saturating_sub(2)), style(DIM, None));
    vec![b.finish(None), d.finish(None)]
}

/// What the focused name is to the file at `path`, if it is focused and answered.
fn role_of<'a>(state: &'a State, path: &str) -> Option<&'a FileRole> {
    let name = &state.symbol.as_ref()?.name;
    state.symbols.get(name)?.by_file.get(path)
}

fn panel(title: String, focused: bool) -> Block<'static> {
    panel_titled(title, focused, None)
}

/// A panel whose title can take a color (the role of the file shown).
fn panel_titled(title: String, focused: bool, color: Option<Color>) -> Block<'static> {
    let border = if focused {
        style(Color::Cyan, None)
    } else {
        style(DIM, None)
    };
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(border)
        .title(Span::styled(
            format!(" {title} "),
            match color {
                Some(c) => Style::default().fg(c).add_modifier(Modifier::BOLD),
                None => Style::default().add_modifier(Modifier::BOLD),
            },
        ))
}

/// The header: the "Why" text wrapped to a readable width, the ID on the
/// right of the first line, the counts, then a rule.
fn header_lines(state: &State, w: usize) -> Vec<Line<'static>> {
    let v = &state.view;
    let (added, removed) = v
        .files
        .iter()
        .fold((0, 0), |a, f| (a.0 + f.added, a.1 + f.removed));
    let notes = v
        .files
        .iter()
        .flat_map(|f| &f.blocks)
        .filter(|b| b.note.is_some())
        .count()
        + v.orphans.len();
    let title = if v.why.is_empty() {
        "Changes".to_string()
    } else {
        format!("Why: {}", show(&v.why))
    };
    let id = v.id.clone().unwrap_or_default();
    let room = w.saturating_sub(cols(&id) + 3).min(WHY_MAX);
    let mut why = wrap(&title, room);
    if why.len() > WHY_LINES {
        why.truncate(WHY_LINES);
        let last = &mut why[WHY_LINES - 1];
        *last = format!("{}…", clip(last, room.saturating_sub(1)));
    }
    let mut out = Vec::new();
    for (i, text) in why.iter().enumerate() {
        let mut l = Builder::new(w);
        l.push(" ", Style::default());
        l.push(text, Style::default().add_modifier(Modifier::BOLD));
        if i == 0 {
            let pad = w.saturating_sub(cols(text) + cols(&id) + 2);
            l.push(&" ".repeat(pad), Style::default());
            l.push(&id, style(Color::Cyan, None));
        }
        out.push(l.finish(None));
    }
    // Line 2: where we are (repo or folder), then the counts.
    let mut l2 = Builder::new(w);
    l2.push(" ", Style::default());
    if !v.place.is_empty() {
        let place = fit_tail(&show(&v.place), w.saturating_sub(40).max(12));
        l2.push(
            &place,
            style(Color::Cyan, None).add_modifier(Modifier::BOLD),
        );
        l2.push("  ·  ", style(DIM, None));
    }
    l2.push(
        &format!(
            "{} file{}  +{added} -{removed}  {notes} note{}",
            v.files.len(),
            if v.files.len() == 1 { "" } else { "s" },
            if notes == 1 { "" } else { "s" }
        ),
        style(Color::Gray, None),
    );
    out.push(l2.finish(None));
    out.push(Line::from(Span::styled("─".repeat(w), style(DIM, None))));
    out
}

/// The key list at the bottom: keys bright, what they do dim.
fn footer(state: &State, width: usize) -> Line<'static> {
    let keys: Vec<(&str, &str)> = if state.map.is_some() {
        vec![
            ("j k", "step"),
            ("enter", "play from here"),
            ("esc", "close"),
            ("q", "quit"),
        ]
    } else if state.play.is_some() {
        vec![
            ("space", "next"),
            ("b", "back"),
            ("r", "replay"),
            ("m", "map"),
            ("j k", "scroll"),
            ("esc", "stop"),
            ("q", "quit"),
        ]
    } else {
        normal_keys(state)
    };
    let mut b = Builder::new(width);
    for (k, what) in keys {
        b.push(" ", Style::default());
        b.push(k, style(Color::Gray, None).add_modifier(Modifier::BOLD));
        b.push(&format!(" {what}  "), style(DIM, None));
    }
    b.finish(None)
}

fn normal_keys(state: &State) -> Vec<(&'static str, &'static str)> {
    let mut keys = vec![("j k", "scroll")];
    if state.view.files.len() > 1 {
        keys.push(("tab", "list"));
        keys.push(("]f [f", "file"));
    }
    keys.extend([("]b [b", "block"), ("space", "flip"), ("d", "classic")]);
    if !state.view.story.is_empty() {
        keys.push(("p", "play"));
        keys.push(("m", "map"));
    }
    keys.extend([("w", "words"), ("q", "quit")]);
    keys
}

/// One line of the story map, coloured by its spans. The cursor step is drawn reversed.
fn map_line(
    line: &str,
    spans: &[&crate::storymap::Span],
    cursor: &[(usize, usize)],
) -> Line<'static> {
    use crate::storymap::SpanKind;
    use unicode_width::UnicodeWidthChar;
    let style_at = |col: usize| -> Style {
        let mut st = Style::default();
        for sp in spans.iter().filter(|s| s.start <= col && col < s.end) {
            st = match sp.kind {
                SpanKind::Now => style(Color::Cyan, None).add_modifier(Modifier::BOLD),
                SpanKind::Done | SpanKind::Link => style(DIM, None),
                SpanKind::LinkNow => style(Color::Cyan, None),
            };
        }
        if cursor.iter().any(|&(a, b)| a <= col && col < b) {
            st = st.add_modifier(Modifier::REVERSED);
        }
        st
    };
    let mut out: Vec<Span<'static>> = Vec::new();
    let (mut run, mut run_style, mut col) = (String::new(), Style::default(), 0usize);
    for ch in line.chars() {
        let st = style_at(col);
        if st != run_style && !run.is_empty() {
            out.push(Span::styled(std::mem::take(&mut run), run_style));
        }
        run_style = st;
        run.push(ch);
        col += UnicodeWidthChar::width(ch).unwrap_or(0);
    }
    if !run.is_empty() {
        out.push(Span::styled(run, run_style));
    }
    Line::from(out)
}

/// The story map: a popup over the diff. Boxes when they fit, else the tree.
fn draw_map(state: &State, f: &mut Frame, area: Rect) {
    use crate::storymap::{self, Mark};
    let Some(ms) = &state.map else {
        return;
    };
    // the full width, so no border of the panels underneath shows at the sides; the first
    // line (the "Why") and the footer stay
    let r = Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(2));
    if r.width < 6 || r.height < 4 {
        return;
    }
    let (iw, ih) = ((r.width - 2) as usize, (r.height - 2) as usize);
    let story = &state.view.story;
    let infos: Vec<storymap::StepInfo> = story
        .iter()
        .map(|st| storymap::StepInfo {
            path: st.path.clone(),
            lines: st.lines,
            text: st
                .what
                .clone()
                .filter(|w| !w.trim().is_empty())
                .unwrap_or_else(|| st.why.clone()),
        })
        .collect();
    let links: Vec<storymap::Link> = state
        .view
        .links
        .iter()
        .map(|l| storymap::Link { from: l.from, to: l.to, why: l.why.clone() })
        .collect();
    let at = state.play.as_ref().map(|p| p.at);
    let marks: Vec<Mark> = (0..story.len())
        .map(|i| match at {
            Some(a) if i < a => Mark::Done,
            Some(a) if i == a => Mark::Now,
            _ => Mark::Later,
        })
        .collect();
    let m = storymap::render(&infos, &links, &marks, iw, ih);

    // scroll so that the rows of the cursor step are in view
    let mut rows: Vec<usize> = m
        .regions
        .iter()
        .filter(|r| r.step == ms.cursor)
        .map(|r| r.row)
        .collect();
    rows.sort_unstable();
    let mut top = 0;
    if let (Some(&first), Some(&last)) = (rows.first(), rows.last()) {
        top = first.saturating_sub(2);
        if last + 1 > top + ih {
            top = (last + 1).saturating_sub(ih).min(first);
        }
    }
    top = top.min(m.lines.len().saturating_sub(ih));

    let lines: Vec<Line<'static>> = m
        .lines
        .iter()
        .enumerate()
        .skip(top)
        .take(ih)
        .map(|(i, l)| {
            let row_spans: Vec<&storymap::Span> = m.spans.iter().filter(|s| s.row == i).collect();
            let cursor: Vec<(usize, usize)> = m
                .regions
                .iter()
                .filter(|r| r.row == i && r.step == ms.cursor)
                .map(|r| (r.start, r.end))
                .collect();
            map_line(l, &row_spans, &cursor)
        })
        .collect();
    f.render_widget(Clear, r);
    let title = if state.view.links_given {
        "Story map"
    } else {
        "Story map (story order, the notes have no links)"
    };
    f.render_widget(Paragraph::new(lines).block(panel(title.into(), true)), r);
}

fn draw_glossary(state: &State, f: &mut Frame, area: Rect) {
    let words = &state.view.words;
    let w = (area.width * 3 / 4).max(30).min(area.width);
    let h = (words.len() as u16 + 2)
        .clamp(3, area.height.saturating_sub(2).max(3))
        .min(area.height);
    let r = Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    );
    let lines: Vec<Line<'static>> = if words.is_empty() {
        vec![Line::from(Span::styled(
            "No words in these notes.",
            style(DIM, None),
        ))]
    } else {
        words
            .iter()
            .map(|x| {
                Line::from(vec![
                    Span::styled(show(&x.word), Style::default().add_modifier(Modifier::BOLD)),
                    Span::raw(format!(": {}", show(&x.meaning))),
                ])
            })
            .collect()
    };
    f.render_widget(Clear, r);
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(panel("Words (esc to close)".into(), true)),
        r,
    );
}

pub fn draw(state: &State, theme: &Theme, f: &mut Frame, now: Instant) {
    let area = f.area();
    if area.width < MIN_W || area.height < MIN_H {
        let p = Paragraph::new("Make the window bigger")
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true });
        f.render_widget(p, area);
        *state.hits.borrow_mut() = HitMap::default();
        return;
    }
    let mut hits = HitMap::default();
    let header = header_lines(state, area.width as usize);
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(header.len() as u16),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    f.render_widget(Paragraph::new(header), head);

    if state.view.files.is_empty() && state.play.is_none() {
        let orphans = orphan_lines(state, body.width as usize);
        let oh = (orphans.len() as u16).min(body.height / 2);
        f.render_widget(
            Paragraph::new(orphans),
            Rect::new(body.x, body.y, body.width, oh),
        );
        let p = Paragraph::new("No changes to show.").alignment(Alignment::Center);
        let mid = Rect::new(body.x, body.y + body.height / 2, body.width, 1);
        f.render_widget(p, mid);
    } else {
        // One file needs no list: its name is already on the diff box.
        let one_file = state.view.files.len() <= 1;
        let left_w = if one_file {
            0
        } else {
            (area.width / 3).clamp(24, 48)
        };
        let [left, right] =
            Layout::horizontal([Constraint::Length(left_w), Constraint::Min(0)]).areas(body);

        if !one_file {
            let files_block = panel("Files".into(), state.focus == Focus::Files);
            let inner = files_block.inner(left);
            // Keep the selected file in view. Each file takes two lines.
            let fit = (inner.height as usize / 2).max(1);
            let skip = (state.file + 1).saturating_sub(fit);
            let list: Vec<Line<'static>> = state
                .view
                .files
                .iter()
                .enumerate()
                .skip(skip)
                .flat_map(|(i, fv)| {
                    let role = role_of(state, &fv.path);
                    file_lines(fv, i == state.file, theme, inner.width as usize, role)
                })
                .collect();
            f.render_widget(Paragraph::new(list).block(files_block), left);
            hits.list = inner;
            for (n, i) in (skip..state.view.files.len()).enumerate() {
                let y = inner.y + (n * 2) as u16;
                if y >= inner.y + inner.height {
                    break;
                }
                let h = 2.min(inner.y + inner.height - y);
                hits.files.push((Rect::new(inner.x, y, inner.width, h), i));
            }
        }

        // No file when a walk runs over a clean tree.
        let file = state.view.files.get(state.file).or(state.view.files.last());
        let title = match (&state.look, file) {
            (Some(l), _) if state.play.is_some() => show(&l.path),
            (Some(l), _) => format!("{}  (file view, esc to go back)", show(&l.path)),
            (None, Some(file)) => {
                let status = match file.status {
                    FileStatus::Added => "  (new file)",
                    FileStatus::Deleted => "  (deleted)",
                    FileStatus::Renamed => "  (renamed)",
                    FileStatus::Modified => "",
                };
                format!(
                    "{}{status}  +{} -{}",
                    show(&file.path),
                    file.added,
                    file.removed
                )
            }
            (None, None) => String::new(),
        };
        // The title takes the focused name's role for the file on screen.
        let shown_path = state
            .look
            .as_ref()
            .map_or_else(|| file.map_or("", |f| f.path.as_str()), |l| l.path.as_str());
        let role = role_of(state, shown_path);
        let (title, color) = match role {
            Some(r) if r.defines => (format!("◆ {title}"), Some(theme.defined_color())),
            Some(r) if r.uses > 0 => (format!("→{} {title}", r.uses), Some(theme.used_color())),
            _ => (title, None),
        };
        let diff_block = panel_titled(title, state.focus == Focus::Diff || one_file, color);
        let inner = diff_block.inner(right);
        f.render_widget(diff_block, right);
        hits.diff = inner;

        let orphans = if state.play.is_some() {
            play_card(state, inner.width as usize, now)
        } else if state.look.is_some() {
            Vec::new()
        } else {
            orphan_lines(state, inner.width as usize)
        };
        let oh = orphans.len().min(inner.height as usize / 2);
        let [strip, pane] =
            Layout::vertical([Constraint::Length(oh as u16), Constraint::Min(0)]).areas(inner);
        f.render_widget(Paragraph::new(orphans[..oh].to_vec()), strip);

        let h = pane.height as usize;
        let w = pane.width as usize;
        let metas = if let Some(look) = &state.look {
            let (lines, metas) = look_window(look, theme, w, h);
            f.render_widget(Paragraph::new(lines), pane);
            metas
        } else if state.awaiting_step_file() {
            Vec::new()
        } else {
            // First pass only measures: where each block starts and how long
            // the file is. `state.scroll` counts from the current block's start.
            let (_, total, starts, _) = diff_window(state, theme, w, now, 0, 0);
            let base = starts.get(state.block).copied().unwrap_or(0);
            let max_abs = total.saturating_sub(h);
            let abs = (base + state.scroll).min(max_abs);
            let (lines, _, _, metas) = diff_window(state, theme, w, now, abs, h);
            state.max_scroll.set(max_abs.saturating_sub(base));
            state.top.set(abs);
            state.max_top.set(max_abs);
            *state.block_starts.borrow_mut() = starts;
            f.render_widget(Paragraph::new(lines), pane);
            metas
        };
        hits.rows = metas
            .into_iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let mut m = m?;
                m.y = pane.y + i as u16;
                m.x = pane.x + GUTTER;
                Some(m)
            })
            .collect();
        underline_hovered(state, f);
        draw_panel(state, theme, f, pane, &mut hits);
    }

    f.render_widget(Paragraph::new(footer(state, foot.width as usize)), foot);
    *state.hits.borrow_mut() = hits;

    if state.glossary {
        draw_glossary(state, f, area);
    }
    if state.map.is_some() {
        draw_map(state, f, area);
    }
}

#[cfg(test)]
pub fn render_buffer(
    state: &State,
    theme: &Theme,
    w: u16,
    h: u16,
    now: Instant,
) -> ratatui::buffer::Buffer {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw(state, theme, f, now)).unwrap();
    term.backend().buffer().clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Icons;
    use crate::ui::lookup::{Req, Resp};
    use crate::ui::state::State;
    use crate::ui::state::{PanelAction, SymbolFocus};
    use crate::ui::view::build_view;
    use crate::ui::view::testutil::{DIFF, NOTES, view};
    use crossterm::event::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::buffer::Buffer;
    use ratatui::style::Color;
    use std::time::{Duration, Instant};

    const TRUE: Theme = Theme {
        truecolor: true,
        icons: Icons::Plain,
        syntax: true,
    };
    const PLAIN: Theme = Theme {
        truecolor: false,
        icons: Icons::Plain,
        syntax: false,
    };

    fn press(s: &mut State, c: char, now: Instant) {
        s.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE), now);
    }

    fn state() -> State {
        State::new(view(), true, 300)
    }

    fn rows_of(buf: &Buffer) -> Vec<Vec<char>> {
        let a = buf.area;
        (0..a.height)
            .map(|y| {
                (0..a.width)
                    .flat_map(|x| buf[(x, y)].symbol().chars().next())
                    .collect()
            })
            .collect()
    }

    fn row_text(buf: &Buffer, y: usize) -> String {
        rows_of(buf)[y].iter().collect()
    }

    fn row_y(buf: &Buffer, needle: &str) -> usize {
        (0..buf.area.height as usize)
            .find(|&y| row_text(buf, y).contains(needle))
            .unwrap_or_else(|| panic!("no row with {needle:?}\n{}", text(buf)))
    }

    fn x_in_row(buf: &Buffer, y: usize, needle: &str) -> u16 {
        let row = &rows_of(buf)[y];
        let n: Vec<char> = needle.chars().collect();
        row.windows(n.len())
            .position(|w| w == n.as_slice())
            .unwrap_or_else(|| panic!("{needle:?} not in row {y}")) as u16
    }

    fn text(buf: &Buffer) -> String {
        (0..buf.area.height as usize)
            .map(|y| row_text(buf, y))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn draw_at(s: &State, t: &Theme, w: u16, h: u16, now: Instant) -> Buffer {
        render_buffer(s, t, w, h, now)
    }

    fn draw(s: &State, t: &Theme) -> Buffer {
        draw_at(s, t, 100, 30, Instant::now())
    }

    #[test]
    fn shows_overview_files_and_cards() {
        let out = text(&draw(&state(), &TRUE));
        for want in [
            "lets users upload in chunks",
            "buf.c",
            "+1 line",
            "max: 10 -> 20",
            "copy could overflow",
            "╭",
            "a3f9",
        ] {
            assert!(out.contains(want), "missing {want:?}\n{out}");
        }
    }

    #[test]
    fn after_shows_only_new_code_and_before_only_old() {
        let t0 = Instant::now();
        let mut s = state();
        let after = draw_at(&s, &TRUE, 100, 30, t0);
        let row = row_text(&after, row_y(&after, "int max"));
        assert!(
            row.contains("int max = 20;") && !row.contains("10"),
            "{row}"
        );
        assert!(!text(&after).contains("old()"), "{}", text(&after));

        press(&mut s, ' ', t0);
        let before = draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_secs(5));
        let row = row_text(&before, row_y(&before, "int max"));
        assert!(
            row.contains("int max = 10;") && !row.contains("20"),
            "{row}"
        );
    }

    #[test]
    fn flip_follows_the_block_you_scrolled_to() {
        let t0 = Instant::now();
        let mut s = state();
        let mut buf = draw_at(&s, &TRUE, 100, 14, t0);
        for _ in 0..40 {
            if s.block == 1 {
                break;
            }
            press(&mut s, 'j', t0);
            buf = draw_at(&s, &TRUE, 100, 14, t0);
        }
        assert_eq!(
            s.block,
            1,
            "scrolling never reached block 2\n{}",
            text(&buf)
        );
        assert!(row_text(&buf, row_y(&buf, "block 2 of 2")).contains('▶'));
        press(&mut s, ' ', t0);
        assert_eq!(
            s.side(0, 1),
            Side::Before,
            "space must flip the block on screen"
        );
        assert_eq!(s.side(0, 0), Side::After);
        // And back up: k returns to block 1.
        for _ in 0..40 {
            press(&mut s, 'k', t0);
            let _ = draw_at(&s, &TRUE, 100, 14, t0);
        }
        assert_eq!((s.block, s.top.get()), (0, 0));
    }

    #[test]
    fn removed_slot_keeps_lines_in_place() {
        let d = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,3 +1,2 @@\n a\n-gone();\n c\n";
        let mut s = State::new(build_view(None, &crate::unidiff::parse(d)), true, 300);
        let t0 = Instant::now();
        let after = draw_at(&s, &TRUE, 100, 30, t0);
        assert!(!text(&after).contains("gone()"));
        press(&mut s, ' ', t0);
        let before = draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_secs(5));
        assert!(text(&before).contains("gone()"));
        assert_eq!(row_y(&before, "   c"), row_y(&after, "   c"), "c moved");
    }

    #[test]
    fn added_line_is_green_and_marked() {
        let y_of = |b: &Buffer| row_y(b, "if (n");
        let buf = draw(&state(), &TRUE);
        let y = y_of(&buf);
        assert!(row_text(&buf, y).contains('+'));
        let x = x_in_row(&buf, y, "if (n");
        assert!(matches!(buf[(x, y as u16)].bg, Color::Rgb(..)));
        let buf = draw(&state(), &PLAIN);
        let y = y_of(&buf);
        let x = x_in_row(&buf, y, "if (n");
        assert_eq!(buf[(x, y as u16)].bg, Color::Reset);
        assert_eq!(buf[(x, y as u16)].fg, Color::Green);
    }

    #[test]
    fn before_side_shows_old_value_and_a_slot() {
        let t0 = Instant::now();
        let mut s = state();
        let after = draw_at(&s, &TRUE, 100, 30, t0);
        press(&mut s, ' ', t0);
        let before = draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_secs(5));
        let row = row_text(&before, row_y(&before, "int max"));
        assert!(row.contains("10") && !row.contains("20"), "{row}");
        assert!(text(&before).contains("new line goes here"));
        assert!(!text(&before).contains("return -1"));
        for needle in ["memcpy", "size_t cap"] {
            assert_eq!(
                row_y(&before, needle),
                row_y(&after, needle),
                "{needle} moved"
            );
        }
    }

    #[test]
    fn classic_mode_shows_two_lines() {
        let mut s = state();
        press(&mut s, 'd', Instant::now());
        let buf = draw(&s, &TRUE);
        assert_ne!(row_y(&buf, "int max = 10;"), row_y(&buf, "int max = 20;"));
    }

    #[test]
    fn sweep_reveals_part_of_the_added_line() {
        let t0 = Instant::now();
        let mut s = state();
        press(&mut s, ' ', t0);
        press(&mut s, ' ', t0);
        let mid = draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_millis(150));
        let row = row_text(&mid, row_y(&mid, "if (n"));
        assert!(!row.contains("return"), "{row}");
        let done = draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_millis(400));
        assert!(row_text(&done, row_y(&done, "if (n")).contains("return -1;"));
    }

    #[test]
    fn glossary_popup() {
        let mut s = state();
        press(&mut s, 'w', Instant::now());
        let out = text(&draw(&s, &TRUE));
        assert!(
            out.contains("overflow") && out.contains("writing past the end"),
            "{out}"
        );
    }

    fn long_story_state(n: usize) -> State {
        let mut v = view();
        let step = v.story[0].clone();
        v.story = (0..n)
            .map(|i| crate::ui::view::Step { path: format!("src/f{i}.rs"), ..step.clone() })
            .collect();
        v.links = (1..n)
            .map(|i| crate::ui::view::StepLink { from: i - 1, to: i, why: "next".into() })
            .collect();
        State::new(v, true, 300)
    }

    #[test]
    fn map_popup_shows_the_tree_when_the_graph_does_not_fit() {
        let mut s = long_story_state(4);
        s.view.links.clear(); // four steps side by side do not fit 70 columns
        press(&mut s, 'm', Instant::now());
        let out = text(&draw_at(&s, &TRUE, 70, 30, Instant::now()));
        assert!(out.contains("Story map"), "{out}");
        assert!(out.contains("○ 4  src/f3.rs") && !out.contains('┌'), "{out}");
    }

    #[test]
    fn map_popup_shows_boxes_on_a_wide_screen() {
        let mut s = state();
        press(&mut s, 'm', Instant::now());
        let out = text(&draw_at(&s, &TRUE, 100, 40, Instant::now()));
        assert!(out.contains('┌') && out.contains('▼'), "{out}");
        assert!(out.contains("○ 3"), "{out}");
    }

    #[test]
    fn map_marks_the_play_step() {
        let mut s = state();
        let t = Instant::now();
        press(&mut s, 'p', t);
        press(&mut s, ' ', t); // finish typing
        press(&mut s, ' ', t); // step 2
        press(&mut s, 'm', t);
        let out = text(&draw_at(&s, &TRUE, 100, 40, t));
        assert!(out.contains("✓ 1") && out.contains("▶ 2") && out.contains("○ 3"), "{out}");
    }

    fn find(buf: &Buffer, needle: &str) -> (u16, u16) {
        for (y, row) in rows_of(buf).iter().enumerate() {
            let line: String = row.iter().collect();
            if let Some(i) = line.find(needle) {
                return (line[..i].chars().count() as u16, y as u16);
            }
        }
        panic!("{needle:?} not on screen");
    }

    #[test]
    fn map_cursor_marks_only_the_box_under_it() {
        let mut s = long_story_state(3);
        s.view.links = vec![
            crate::ui::view::StepLink { from: 0, to: 1, why: "a".into() },
            crate::ui::view::StepLink { from: 0, to: 2, why: "b".into() },
        ];
        s.view.links_given = true;
        let t = Instant::now();
        press(&mut s, 'm', t);
        press(&mut s, 'j', t);
        press(&mut s, 'j', t);
        let buf = draw_at(&s, &TRUE, 100, 30, t);
        let rev = |x: u16, y: u16| buf[(x, y)].modifier.contains(Modifier::REVERSED);
        let (x3, y3) = find(&buf, "○ 3");
        let (x2, y2) = find(&buf, "○ 2");
        assert_eq!(y2, y3, "steps 2 and 3 sit side by side");
        assert!(rev(x3, y3), "the box with the cursor is marked");
        assert!(!rev(x2, y2), "the box beside it is not");
        let (x1, y1) = find(&buf, "○ 1");
        assert!(!rev(x1, y1));
    }

    #[test]
    fn map_title_says_when_the_links_are_only_story_order() {
        let mut s = state();
        let t = Instant::now();
        press(&mut s, 'm', t);
        assert!(text(&draw_at(&s, &TRUE, 100, 30, t)).contains("story order"));
        s.view.links_given = true;
        assert!(!text(&draw_at(&s, &TRUE, 100, 30, t)).contains("story order"));
    }

    #[test]
    fn map_footer_keys() {
        let mut s = state();
        let t = Instant::now();
        assert!(text(&draw_at(&s, &TRUE, 100, 30, t)).contains("m map"));
        press(&mut s, 'm', t);
        let out = text(&draw_at(&s, &TRUE, 100, 30, t));
        assert!(out.contains("enter") && out.contains("esc"), "{out}");
        press(&mut s, 'm', t);
        press(&mut s, 'p', t);
        assert!(text(&draw_at(&s, &TRUE, 100, 30, t)).contains("m map"));
    }

    #[test]
    fn map_scrolls_to_the_cursor() {
        let mut s = long_story_state(30);
        let t = Instant::now();
        press(&mut s, 'm', t);
        for _ in 0..25 {
            press(&mut s, 'j', t);
        }
        let out = text(&draw_at(&s, &TRUE, 70, 16, t));
        assert!(out.contains("○ 26"), "{out}");
        assert!(!out.contains("○ 2  "), "{out}");
    }

    #[test]
    fn stale_note_is_labeled() {
        let notes = crate::notes::parse(&NOTES.replace("if (n > cap) return -1;", "gone")).unwrap();
        let v = build_view(Some(&notes), &crate::unidiff::parse(DIFF));
        let out = text(&draw(&State::new(v, true, 300), &TRUE));
        assert!(out.contains("stale"), "{out}");
        assert!(!text(&draw(&state(), &TRUE)).contains("stale"));
    }

    #[test]
    fn block_without_note_has_no_box_but_keeps_changes_row() {
        let mut s = state();
        press(&mut s, ']', Instant::now());
        press(&mut s, 'f', Instant::now());
        let out = text(&draw(&s, &TRUE));
        assert!(!out.contains("╭ Why"), "{out}");
        assert!(out.contains("+1 line"), "{out}");
    }

    #[test]
    fn orphan_notes_are_listed() {
        let notes = crate::notes::parse(&NOTES.replace("\"line\": 40", "\"line\": 900")).unwrap();
        let v = build_view(Some(&notes), &crate::unidiff::parse(DIFF));
        let out = text(&draw(&State::new(v, true, 300), &TRUE));
        assert!(out.contains("not on this diff"), "{out}");
    }

    #[test]
    fn empty_diff_message() {
        let s = State::new(build_view(None, &[]), true, 300);
        assert!(text(&draw(&s, &TRUE)).contains("No changes to show."));
    }

    #[test]
    fn tiny_terminal_message() {
        let buf = draw_at(&state(), &TRUE, 30, 6, Instant::now());
        assert!(text(&buf).contains("Make the window bigger"));
    }

    #[test]
    fn nerd_icons_only_when_configured() {
        let pua = |s: &str| s.chars().any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c));
        assert!(!pua(&text(&draw(&state(), &TRUE))));
        let nerd = Theme {
            truecolor: true,
            icons: Icons::Nerd,
            syntax: true,
        };
        assert!(pua(&text(&draw(&state(), &nerd))));
    }

    #[test]
    fn control_characters_in_code_are_not_drawn() {
        let d = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b\u{1b}[2Jc\u{7}\td\n";
        let v = build_view(None, &crate::unidiff::parse(d));
        let out = text(&draw(&State::new(v, true, 300), &TRUE));
        assert!(!out.contains('\u{1b}') && !out.contains('\u{7}'), "{out:?}");
    }

    #[test]
    fn long_and_multibyte_lines_do_not_panic() {
        let long = "é".repeat(600);
        let d = format!("diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-{long}\n+{long}x\n");
        let v = build_view(None, &crate::unidiff::parse(&d));
        let s = State::new(v, true, 300);
        for (w, h) in [(100, 30), (61, 12), (200, 50)] {
            let _ = draw_at(&s, &TRUE, w, h, Instant::now());
        }
    }

    fn added_file_diff(name: &str, n: usize) -> String {
        let mut d = format!(
            "diff --git a/{name} b/{name}\nnew file mode 100644\n--- /dev/null\n+++ b/{name}\n@@ -0,0 +1,{n} @@\n"
        );
        for i in 0..n {
            d.push_str(&format!("+row {i}\n"));
        }
        d
    }

    #[test]
    fn huge_block_scrolls_to_the_right_place() {
        let files = crate::unidiff::parse(&added_file_diff("big.txt", 70_000));
        let mut s = State::new(build_view(None, &files), true, 300);
        let t = Instant::now();
        let _ = draw_at(&s, &TRUE, 100, 30, t);
        s.scroll = 66_000;
        let out = text(&draw_at(&s, &TRUE, 100, 30, t));
        // header line + changes line come first, so line 66000 is row 65998
        assert!(out.contains("row 65998"), "{out}");
    }

    #[test]
    fn orphans_stay_visible_and_are_counted() {
        let files = crate::unidiff::parse(&added_file_diff("big.txt", 100));
        let notes = crate::notes::parse(&NOTES.replace("src/buf.c", "gone.c")).unwrap();
        let mut s = State::new(build_view(Some(&notes), &files), true, 300);
        for _ in 0..4 {
            press(&mut s, 'k', Instant::now());
        }
        let out = text(&draw(&s, &TRUE));
        assert!(out.contains("not on this diff"), "{out}");
        assert!(out.contains("1 note"), "{out}");
    }

    #[test]
    fn a_walk_over_unchanged_code_shows_the_code() {
        let notes = crate::notes::parse(
            r#"{"id": "b0b0", "created": "2026-12-30T10:00:00Z", "title": "tour",
                "source": {"kind": "worktree"}, "why": "a tour", "blocks": [], "story": [
                {"file": "lib/a.go", "lines": [3, 4], "why": "start here"}]}"#,
        )
        .unwrap();
        let mut s = State::new(build_view(Some(&notes), &[]), true, 300);
        s.start_play(Instant::now());
        let loading = text(&draw(&s, &TRUE));
        assert!(loading.contains("start here"), "{loading}");
        s.on_resp(crate::ui::lookup::Resp::File(
            "lib/a.go".into(),
            Some("alpha\nbravo\ncharlie\ndelta\necho\n".into()),
        ));
        let buf = draw(&s, &TRUE);
        let out = text(&buf);
        for want in ["start here", "lib/a.go", "charlie", "echo"] {
            assert!(out.contains(want), "{out}");
        }
        for unwanted in ["No changes to show.", "esc to go back", "Nothing changed"] {
            assert!(!out.contains(unwanted), "{out}");
        }
        assert_eq!(cell(&buf, "delta").bg, cell(&buf, "charlie").bg);
        assert_ne!(cell(&buf, "delta").bg, cell(&buf, "echo").bg);
    }

    #[test]
    fn a_walk_step_with_a_missing_file_says_so() {
        let notes = crate::notes::parse(
            r#"{"id": "b0b0", "created": "2026-12-30T10:00:00Z", "title": "tour",
                "source": {"kind": "worktree"}, "why": "a tour", "blocks": [], "story": [
                {"file": "gone.go", "lines": [1, 1], "why": "start here"}]}"#,
        )
        .unwrap();
        let mut s = State::new(build_view(Some(&notes), &[]), true, 300);
        s.start_play(Instant::now());
        s.outbox.clear();
        s.on_resp(crate::ui::lookup::Resp::File("gone.go".into(), None));
        let out = text(&draw(&s, &TRUE));
        assert!(out.contains("Cannot read this file."), "{out}");
    }

    #[test]
    fn empty_diff_still_lists_notes() {
        let notes = crate::notes::parse(NOTES).unwrap();
        let s = State::new(build_view(Some(&notes), &[]), true, 300);
        let out = text(&draw(&s, &TRUE));
        assert!(out.contains("No changes to show."), "{out}");
        assert!(out.contains("not on this diff"), "{out}");
    }

    #[test]
    fn file_list_scrolls_with_the_selection() {
        let d: String = (0..15)
            .map(|i| added_file_diff(&format!("f{i:02}.txt"), 1))
            .collect();
        let mut s = State::new(build_view(None, &crate::unidiff::parse(&d)), true, 300);
        for _ in 0..14 {
            press(&mut s, ']', Instant::now());
            press(&mut s, 'f', Instant::now());
        }
        let buf = draw_at(&s, &TRUE, 100, 16, Instant::now());
        let y = row_y(&buf, "> f14.txt");
        assert!(row_text(&buf, y).contains("f14.txt"));
    }

    #[test]
    fn before_side_keeps_new_line_numbers() {
        let d = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -9,3 +9,2 @@\n ctx\n-aaa bbb ccc\n-x = 1;\n+x = 2;\n";
        let mut s = State::new(build_view(None, &crate::unidiff::parse(d)), true, 300);
        press(&mut s, ' ', Instant::now());
        let buf = draw_at(&s, &TRUE, 100, 30, Instant::now() + Duration::from_secs(5));
        let row = row_text(&buf, row_y(&buf, "x = 1;"));
        assert!(row.contains("10 ~"), "{row}");
    }

    #[test]
    fn files_without_text_blocks_say_why() {
        let d = "diff --git a/e.txt b/e.txt\nnew file mode 100644\nindex 0000000..e69de29\n\
diff --git a/old.txt b/new.txt\nsimilarity index 100%\nrename from old.txt\nrename to new.txt\n\
diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n";
        let mut s = State::new(build_view(None, &crate::unidiff::parse(d)), true, 300);
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen.push(text(&draw(&s, &TRUE)));
            press(&mut s, ']', Instant::now());
            press(&mut s, 'f', Instant::now());
        }
        assert!(seen[0].contains("Empty new file"), "{}", seen[0]);
        assert!(
            seen[1].contains("Renamed, no changes inside"),
            "{}",
            seen[1]
        );
        assert!(seen[2].contains("mode or permissions only"), "{}", seen[2]);
    }

    #[test]
    fn changed_line_is_tinted_across_the_row() {
        let buf = draw(&state(), &TRUE);
        let y = row_y(&buf, "int max") as u16;
        // A plain word on the row and the far end of the row share the tint.
        let x = x_in_row(&buf, y as usize, "int");
        let tint = buf[(x, y)].bg;
        assert!(matches!(tint, Color::Rgb(..)), "{tint:?}");
        assert_eq!(buf[(97, y)].bg, tint);
        // Context lines are brighter than the line numbers.
        let cy = row_y(&buf, "size_t cap") as u16;
        let cx = x_in_row(&buf, cy as usize, "size_t");
        assert_ne!(buf[(cx, cy)].fg, DIM);
    }

    fn one_file_diff() -> &'static str {
        "diff --git a/s.c b/s.c\n--- a/s.c\n+++ b/s.c\n@@ -1,3 +1,3 @@\n a\n-beep(100);\n+beep(20000);\n c\n"
    }

    fn one_file(notes: bool) -> State {
        let n = crate::notes::parse(&NOTES.replace("src/buf.c", "s.c")).unwrap();
        let files = crate::unidiff::parse(one_file_diff());
        State::new(build_view(notes.then_some(&n), &files), true, 300)
    }

    #[test]
    fn one_file_hides_the_list() {
        let out = text(&draw(&one_file(true), &TRUE));
        assert!(!out.contains("Files"), "{out}");
        assert!(out.contains("s.c  +1 -1"), "{out}");
        assert!(!out.contains("tab list"), "{out}");
        assert!(text(&draw(&state(), &TRUE)).contains("Files"));
    }

    #[test]
    fn block_without_note_says_so_only_when_notes_are_open() {
        let out = text(&draw(&one_file(true), &TRUE));
        assert!(out.contains("No note for this block."), "{out}");
        let out = text(&draw(&one_file(false), &TRUE));
        assert!(!out.contains("No note"), "{out}");
    }

    #[test]
    fn long_why_wraps_at_a_readable_width() {
        let why = "word ".repeat(60);
        let notes =
            crate::notes::parse(&NOTES.replace("lets users upload in chunks", why.trim())).unwrap();
        let v = build_view(Some(&notes), &crate::unidiff::parse(DIFF));
        let buf = draw_at(&State::new(v, true, 300), &TRUE, 200, 40, Instant::now());
        for y in 0..WHY_LINES {
            let row = row_text(&buf, y);
            let text_end = row
                .trim_end_matches([' ', 'a', '3', 'f', '9'])
                .trim_end()
                .chars()
                .count();
            assert!(text_end <= WHY_MAX + 1, "row {y} too wide: {row}");
        }
        assert!(row_text(&buf, WHY_LINES - 1).contains('…'));
        assert!(row_text(&buf, 0).trim_end().ends_with("a3f9"));
    }

    #[test]
    fn note_sits_beside_the_code_on_wide_screens() {
        let buf = draw_at(&state(), &TRUE, 220, 40, Instant::now());
        let y = row_y(&buf, "copy could overflow");
        let head = row_y(&buf, "block 1 of 2");
        assert!(
            y <= head + 3,
            "card should start next to the block, not under it"
        );
        assert!(x_in_row(&buf, y, "copy") > 100);
        // A narrow screen keeps the card above the code.
        let buf = draw(&state(), &TRUE);
        assert!(row_y(&buf, "copy could overflow") < row_y(&buf, "size_t cap"));
    }

    #[test]
    fn diff_box_keeps_its_right_border() {
        for w in [100u16, 157, 220] {
            let buf = draw_at(&state(), &TRUE, w, 30, Instant::now());
            let y = row_y(&buf, "src/buf.c  +3 -2") as u16;
            assert_eq!(buf[(w - 1, y)].symbol(), "╮", "width {w}");
        }
    }

    /// The fixture view with real C syntax colors for `src/buf.c`.
    fn colored() -> State {
        use crate::syntax::{Lang, color_lines};
        let pad = "\n".repeat(37);
        let old = format!("{pad}size_t cap = buf->cap;\nint max = 10;\nmemcpy(dst, src, n);\n");
        let new = format!(
            "{pad}size_t cap = buf->cap;\nint max = 20;\nif (n > cap) return -1;\nmemcpy(dst, src, n);\n"
        );
        let mut v = view();
        v.files[0].colors = Some(FileColors {
            old: color_lines(Lang::C, &old, &[(38, 40)]),
            new: color_lines(Lang::C, &new, &[(38, 41)]),
        });
        State::new(v, true, 300)
    }

    fn cell<'a>(buf: &'a Buffer, needle: &str) -> &'a ratatui::buffer::Cell {
        let y = row_y(buf, needle);
        let x = x_in_row(buf, y, needle);
        &buf[(x, y as u16)]
    }

    #[test]
    fn added_row_uses_syntax_colors_on_green_tint() {
        let buf = draw(&colored(), &TRUE);
        let c = cell(&buf, "if (n");
        assert_eq!(c.fg, kind_color(Kind::Keyword, false));
        assert_eq!(c.bg, Color::Rgb(20, 54, 34));
    }

    #[test]
    fn no_colors_or_syntax_off_looks_like_today() {
        let buf = draw(&state(), &TRUE);
        assert_eq!(cell(&buf, "if (n").fg, Color::Green);
        let off = Theme {
            syntax: false,
            ..TRUE
        };
        let buf = draw(&colored(), &off);
        assert_eq!(cell(&buf, "if (n").fg, Color::Green);
    }

    #[test]
    fn changed_word_has_strong_tint_and_syntax_fg() {
        let buf = draw(&colored(), &TRUE);
        let y = row_y(&buf, "int max");
        let x = x_in_row(&buf, y, "20");
        let c = &buf[(x, y as u16)];
        assert_eq!(c.bg, INS_BG);
        assert_eq!(c.fg, kind_color(Kind::Number, false));
        // `int` on the same row is a type, on the amber row tint.
        let xi = x_in_row(&buf, y, "int");
        assert_eq!(buf[(xi, y as u16)].fg, kind_color(Kind::Type, false));
        // Context rows use dimmer syntax colors.
        assert_eq!(cell(&buf, "size_t").fg, kind_color(Kind::Type, true));
    }

    #[test]
    fn before_side_colors_the_old_line() {
        let t0 = Instant::now();
        let mut s = colored();
        press(&mut s, ' ', t0);
        let buf = draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_secs(5));
        let y = row_y(&buf, "int max");
        let x = x_in_row(&buf, y, "10");
        assert_eq!(buf[(x, y as u16)].bg, DEL_BG);
        assert_eq!(buf[(x, y as u16)].fg, kind_color(Kind::Number, false));
    }

    #[test]
    fn tabs_keep_colors_on_the_right_word() {
        use crate::syntax::{Lang, color_lines};
        let d = "diff --git a/t.c b/t.c\n--- a/t.c\n+++ b/t.c\n@@ -1 +1,2 @@\n x;\n+\tint y;\n";
        let mut v = build_view(None, &crate::unidiff::parse(d));
        v.files[0].colors = Some(FileColors {
            old: None,
            new: color_lines(Lang::C, "x;\n\tint y;\n", &[(1, 2)]),
        });
        let buf = draw(&State::new(v, true, 300), &TRUE);
        let y = row_y(&buf, "int y");
        let x = x_in_row(&buf, y, "int y");
        assert_eq!(buf[(x, y as u16)].fg, kind_color(Kind::Type, false));
        assert_eq!(buf[(x - 1, y as u16)].symbol(), " ", "tab became spaces");
    }

    #[test]
    fn play_card_shows_step_and_why() {
        let t0 = Instant::now();
        let mut s = state();
        press(&mut s, 'p', t0);
        let out = text(&draw_at(&s, &TRUE, 100, 30, t0));
        for want in [
            "Step 1 of 3",
            "src/buf.c, lines 38 to 41",
            "copy could overflow",
            "esc stop",
        ] {
            assert!(out.contains(want), "missing {want:?}\n{out}");
        }
        assert!(!out.contains("╭ Why"), "note cards hide during Play\n{out}");
        // Normal mode lists the play key.
        assert!(text(&draw(&state(), &TRUE)).contains("p play"));
    }

    #[test]
    fn typing_shows_part_of_the_added_line() {
        let t0 = Instant::now();
        let mut s = state();
        press(&mut s, 'p', t0);
        let mid = t0 + Duration::from_millis(700 + 270);
        let buf = draw_at(&s, &TRUE, 100, 30, mid);
        let row = row_text(&buf, row_y(&buf, "if (n"));
        assert!(row.contains("if (n > c█"), "{row}");
        assert!(!row.contains("return"), "{row}");
        // The changed line before it is done: new value only.
        let row = row_text(&buf, row_y(&buf, "int max"));
        assert!(
            row.contains("int max = 20;") && !row.contains("10"),
            "{row}"
        );
    }

    #[test]
    fn later_steps_show_before() {
        let t0 = Instant::now();
        let mut s = state();
        press(&mut s, 'p', t0);
        let out = text(&draw_at(&s, &TRUE, 100, 30, t0));
        assert!(out.contains("int max = 10;"), "{out}");
        assert!(out.contains("old();") && !out.contains("new();"), "{out}");
        // Finish step 1 and go on: step 1 shows After.
        press(&mut s, ' ', t0);
        press(&mut s, ' ', t0);
        let out = text(&draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_secs(9)));
        assert!(out.contains("Step 2 of 3"), "{out}");
        assert!(out.contains("new();"), "{out}");
    }

    #[test]
    fn last_step_says_the_story_ended() {
        let d = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,3 +1,4 @@\n fn main() {\n-    let x = 1;\n+    let x = 2; // two\n+    println!(\"{x}\");\n }\n";
        let mut s = State::new(build_view(None, &crate::unidiff::parse(d)), true, 300);
        let t0 = Instant::now();
        press(&mut s, 'p', t0);
        let early = text(&draw_at(&s, &TRUE, 100, 30, t0));
        assert!(!early.contains("End of the story"), "{early}");
        let out = text(&draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_secs(5)));
        assert!(out.contains("End of the story. esc to leave."), "{out}");
        assert!(out.contains("println!"), "{out}");
    }

    #[test]
    fn typing_multibyte_does_not_panic() {
        let d = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n-héllo wörld ünïcode\n-gone é\n+héllo wörld çhanged\n";
        let mut s = State::new(build_view(None, &crate::unidiff::parse(d)), true, 300);
        let t0 = Instant::now();
        press(&mut s, 'p', t0);
        for ms in (0..4000).step_by(37) {
            let _ = draw_at(&s, &TRUE, 100, 30, t0 + Duration::from_millis(ms));
        }
    }

    fn long_paths_state() -> State {
        let mut d = String::new();
        for p in [
            "example-alerts/services/app.go",
            "integrations/chat/webhook/services/handler_messages.go",
            "integrations/chat/webhook/services/handler_messages_test.go",
            "integrations/chat/webhook/services/types.go",
        ] {
            d.push_str(&added_file_diff(p, 1));
        }
        State::new(build_view(None, &crate::unidiff::parse(&d)), true, 300)
    }

    #[test]
    fn file_list_shows_name_then_folder_never_cut_mid_word() {
        let buf = draw_at(&long_paths_state(), &TRUE, 100, 30, Instant::now());
        let out = text(&buf);
        // The file name has its own line, whole.
        for name in ["app.go", "handler_messages.go", "types.go"] {
            assert!(out.contains(name), "missing {name}\n{out}");
        }
        // The folder is on the next line and keeps its end, with an ellipsis.
        let y = row_y(&buf, "> app.go");
        let dir = row_text(&buf, y + 1);
        assert!(dir.contains("example-alerts/services/"), "{dir}");
        let y = row_y(&buf, "types.go");
        let dir = row_text(&buf, y + 1);
        assert!(
            dir.contains("…") && dir.contains("webhook/services/"),
            "{dir}"
        );
        // The old list cut paths mid-word, like "rvices/handler_messages.go".
        assert!(!out.contains("rvices/handler"), "{out}");
    }

    #[test]
    fn file_list_scrolls_with_two_lines_per_file() {
        let mut s = long_paths_state();
        for _ in 0..3 {
            press(&mut s, ']', Instant::now());
            press(&mut s, 'f', Instant::now());
        }
        // 4 files need 8 lines; this window has room for 3 files.
        let buf = draw_at(&s, &TRUE, 100, 12, Instant::now());
        assert!(text(&buf).contains("> types.go"), "{}", text(&buf));
    }

    #[test]
    fn header_shows_the_repo_or_folder() {
        let mut v = view();
        v.place = "revai/src/ui".into();
        let out = text(&draw(&State::new(v, true, 300), &TRUE));
        assert!(out.contains("revai/src/ui  ·  2 files"), "{out}");
        // Without a place the counts stay as before.
        assert!(!text(&draw(&state(), &TRUE)).contains("  ·  "));
    }

    #[test]
    fn long_place_keeps_its_end() {
        let mut v = view();
        v.place = format!("{}/deep/folder", "x".repeat(200));
        let out = text(&draw(&State::new(v, true, 300), &TRUE));
        assert!(
            out.contains("…") && out.contains("deep/folder  ·  "),
            "{out}"
        );
    }

    fn mouse(s: &mut State, kind: MouseEventKind, col: u16, row: u16) {
        s.handle_mouse(
            MouseEvent {
                kind,
                column: col,
                row,
                modifiers: KeyModifiers::NONE,
            },
            Instant::now(),
        );
    }

    #[test]
    fn wheel_scrolls_the_diff_three_lines() {
        let files = crate::unidiff::parse(&added_file_diff("big.txt", 200));
        let mut s = State::new(build_view(None, &files), true, 300);
        let _ = draw(&s, &TRUE);
        let d = s.hits.borrow().diff;
        assert!(d.width > 0, "the draw must record the diff rect");
        mouse(&mut s, MouseEventKind::ScrollDown, d.x + 2, d.y + 2);
        assert_eq!(s.scroll, 3);
        mouse(&mut s, MouseEventKind::ScrollDown, d.x + 2, d.y + 2);
        assert_eq!(s.scroll, 6);
        mouse(&mut s, MouseEventKind::ScrollUp, d.x + 2, d.y + 2);
        assert_eq!(s.scroll, 3);
    }

    #[test]
    fn wheel_over_the_list_moves_the_selection() {
        let mut s = state();
        let _ = draw(&s, &TRUE);
        let l = s.hits.borrow().list;
        assert!(l.width > 0, "the draw must record the list rect");
        mouse(&mut s, MouseEventKind::ScrollDown, l.x + 1, l.y + 1);
        assert_eq!(s.file, 1);
        mouse(&mut s, MouseEventKind::ScrollUp, l.x + 1, l.y + 1);
        assert_eq!(s.file, 0);
    }

    #[test]
    fn click_selects_a_file() {
        let mut s = state();
        let _ = draw(&s, &TRUE);
        let r = s.hits.borrow().files[1].0;
        // The second line of the entry (its folder line) counts too.
        mouse(
            &mut s,
            MouseEventKind::Down(MouseButton::Left),
            r.x + 3,
            r.y + 1,
        );
        assert_eq!(s.file, 1);
    }

    #[test]
    fn mouse_outside_everything_is_ignored() {
        let mut s = state();
        let _ = draw(&s, &TRUE);
        for (c, r) in [(0, 0), (999, 999), (50, 0)] {
            mouse(&mut s, MouseEventKind::ScrollDown, c, r);
            mouse(&mut s, MouseEventKind::Down(MouseButton::Left), c, r);
        }
        assert_eq!((s.file, s.scroll), (0, 0));
        // A tiny window draws no layout, so nothing can be hit.
        let _ = draw_at(&s, &TRUE, 30, 6, Instant::now());
        mouse(&mut s, MouseEventKind::ScrollDown, 5, 3);
        mouse(&mut s, MouseEventKind::Down(MouseButton::Left), 5, 3);
        assert_eq!((s.file, s.scroll), (0, 0));
    }

    fn click(s: &mut State, col: u16, row: u16) {
        mouse(s, MouseEventKind::Down(MouseButton::Left), col, row);
    }

    /// Screen cell of the middle of `needle` on its row.
    fn spot(buf: &Buffer, needle: &str) -> (u16, u16) {
        let y = row_y(buf, needle);
        (x_in_row(buf, y, needle) + 1, y as u16)
    }

    #[test]
    fn click_on_a_name_pins_focus_and_requests_it() {
        let mut s = colored();
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "memcpy");
        click(&mut s, x, y);
        assert_eq!(
            s.symbol,
            Some(SymbolFocus {
                name: "memcpy".into(),
                pinned: true
            })
        );
        assert_eq!(
            s.outbox,
            vec![Req::Symbol {
                name: "memcpy".into(),
                near: "src/buf.c".into()
            }]
        );
        click(&mut s, x, y);
        assert_eq!(s.outbox.len(), 1, "asked only once");
    }

    #[test]
    fn hover_rests_then_opens_unpinned() {
        let mut s = colored();
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "memcpy");
        let t0 = Instant::now();
        s.handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Moved,
                column: x,
                row: y,
                modifiers: KeyModifiers::NONE,
            },
            t0,
        );
        s.tick(t0 + Duration::from_millis(249));
        assert_eq!(s.symbol, None);
        s.tick(t0 + Duration::from_millis(250));
        assert_eq!(
            s.symbol,
            Some(SymbolFocus {
                name: "memcpy".into(),
                pinned: false
            })
        );
        assert_eq!(s.outbox.len(), 1);
    }

    #[test]
    fn keywords_and_numbers_do_nothing() {
        let mut s = colored();
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "return");
        click(&mut s, x, y);
        assert_eq!(s.symbol, None, "return is a keyword");
        let (x, y) = spot(&buf, "20");
        click(&mut s, x, y);
        assert_eq!(s.symbol, None, "20 is a number");
        assert!(s.outbox.is_empty());
    }

    #[test]
    fn click_on_a_removed_row_reads_the_old_text() {
        let d =
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,3 +1,2 @@\n a\n-    old_call(x);\n c\n";
        let mut s = State::new(build_view(None, &crate::unidiff::parse(d)), true, 300);
        press(&mut s, 'd', Instant::now()); // classic: removed rows show their text
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "old_call");
        click(&mut s, x, y);
        assert_eq!(s.symbol.map(|f| f.name), Some("old_call".to_string()));
    }

    #[test]
    fn tabs_and_multibyte_land_on_the_right_name() {
        let d = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1,2 @@\n x\n+\tfoo(\u{e9}, bar)\n";
        let mut s = State::new(build_view(None, &crate::unidiff::parse(d)), true, 300);
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "foo(");
        click(&mut s, x, y);
        assert_eq!(s.symbol.take().map(|f| f.name), Some("foo".to_string()));
        let (x, y) = spot(&buf, "bar");
        click(&mut s, x, y);
        assert_eq!(s.symbol.take().map(|f| f.name), Some("bar".to_string()));
        let (x, y) = spot(&buf, "\u{e9}");
        click(&mut s, x, y);
        assert_eq!(s.symbol, None, "one character is not a name");
    }

    #[test]
    fn mouse_ignored_during_play_and_popup_but_the_wheel_scrolls() {
        let mut s = colored();
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "memcpy");
        press(&mut s, 'w', Instant::now()); // words popup open
        click(&mut s, x, y);
        assert_eq!(s.symbol, None);
        press(&mut s, 'w', Instant::now());
        press(&mut s, 'p', Instant::now()); // Play
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "memcpy");
        click(&mut s, x, y);
        assert_eq!(s.symbol, None);
        assert!(s.outbox.is_empty());
    }

    #[test]
    fn esc_clears_focus_and_a_click_on_empty_space_too() {
        let mut s = colored();
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "memcpy");
        click(&mut s, x, y);
        assert!(s.symbol.is_some());
        s.handle_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            Instant::now(),
        );
        assert_eq!(s.symbol, None);
        click(&mut s, x, y);
        let d = s.hits.borrow().diff;
        click(&mut s, d.x + d.width - 2, d.y + d.height - 2);
        assert_eq!(s.symbol, None);
    }

    #[test]
    fn hovered_resolved_name_is_underlined() {
        use crate::nav::{FileRole, Symbol, UseView};
        let mut s = colored();
        let buf = draw(&s, &TRUE);
        let (x, y) = spot(&buf, "memcpy");
        let hover = |s: &mut State| {
            s.handle_mouse(
                MouseEvent {
                    kind: MouseEventKind::Moved,
                    column: x,
                    row: y,
                    modifiers: KeyModifiers::NONE,
                },
                Instant::now(),
            )
        };
        hover(&mut s);
        // Before its answer arrives, nothing is underlined.
        let buf = draw(&s, &TRUE);
        assert!(!buf[(x, y)].modifier.contains(Modifier::UNDERLINED));
        // A name with no definition and no use is not underlined either.
        s.symbols.insert("memcpy".into(), Symbol::default());
        let buf = draw(&s, &TRUE);
        assert!(!buf[(x, y)].modifier.contains(Modifier::UNDERLINED));
        // With a use it is, over the whole name and no further.
        let mut sym = Symbol::default();
        sym.uses.push(UseView {
            path: "a.c".into(),
            line: 1,
            text: "memcpy(a, b, 1);".into(),
        });
        sym.by_file.insert(
            "a.c".into(),
            FileRole {
                defines: false,
                uses: 1,
            },
        );
        s.symbols.insert("memcpy".into(), sym);
        let buf = draw(&s, &TRUE);
        let x0 = x_in_row(&buf, y as usize, "memcpy");
        for dx in 0..6 {
            assert!(
                buf[(x0 + dx, y)].modifier.contains(Modifier::UNDERLINED),
                "col {dx}"
            );
        }
        assert!(
            !buf[(x0 + 6, y)].modifier.contains(Modifier::UNDERLINED),
            "the ( is not part of it"
        );
    }

    fn def_view(path: &str, first: u32, lines: &[&str]) -> crate::nav::DefView {
        crate::nav::DefView {
            kind: "function".into(),
            path: path.into(),
            first,
            last: first + lines.len() as u32 - 1,
            lines: lines.iter().map(|l| l.to_string()).collect(),
            runs: vec![vec![]; lines.len()],
            more: 0,
        }
    }

    fn use_view(path: &str, line: u32, text: &str) -> crate::nav::UseView {
        crate::nav::UseView {
            path: path.into(),
            line,
            text: text.into(),
        }
    }

    /// The fixture with `add` focused and answered: one definition in
    /// `src/lib.go` and two uses.
    fn focused(name: &str, defs: Vec<crate::nav::DefView>) -> State {
        use crate::nav::{FileRole, Symbol};
        let mut s = colored();
        s.symbol = Some(SymbolFocus {
            name: name.into(),
            pinned: true,
        });
        let mut sym = Symbol {
            name: name.into(),
            defs,
            uses: vec![
                use_view("src/buf.c", 41, "add(1)"),
                use_view("other/x.go", 3, "add(2)"),
            ],
            ..Symbol::default()
        };
        sym.by_file.insert(
            "src/buf.c".into(),
            FileRole {
                defines: false,
                uses: 1,
            },
        );
        s.symbols.insert(name.into(), sym);
        s
    }

    fn one_def() -> Vec<crate::nav::DefView> {
        vec![def_view(
            "src/lib.go",
            10,
            &["func add(a int) int {", "\treturn a", "}"],
        )]
    }

    #[test]
    fn panel_leads_with_the_original() {
        let s = focused("add", one_def());
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let out = text(&buf);
        for want in [
            "add",
            "◆ DEFINED",
            "src/lib.go:10",
            "func add(a int) int {",
            "→ USED IN 2 PLACES",
            "src/buf.c:41",
            "add(1)",
            "other/x.go:3",
            "outside this diff",
        ] {
            assert!(out.contains(want), "missing {want:?}\n{out}");
        }
        let (d, code, u) = (
            row_y(&buf, "◆ DEFINED"),
            row_y(&buf, "func add(a int)"),
            row_y(&buf, "→ USED IN"),
        );
        assert!(
            d < code && code < u,
            "definition first, then the uses\n{out}"
        );
        // Only the file that is not in the diff says so.
        assert_eq!(out.matches("outside this diff").count(), 1, "{out}");
    }

    #[test]
    fn click_from_a_use_still_leads_with_the_original() {
        let mut s = colored();
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let (x, y) = spot(&buf, "memcpy");
        click(&mut s, x, y);
        use crate::nav::Symbol;
        s.on_resp(crate::ui::lookup::Resp::Symbol(
            "memcpy".into(),
            Symbol {
                name: "memcpy".into(),
                defs: vec![def_view("src/mem.c", 5, &["void *memcpy(void *d) {", "}"])],
                uses: vec![use_view("src/buf.c", 41, "memcpy(dst, src, n);")],
                ..Symbol::default()
            },
        ));
        let out = text(&draw_at(&s, &TRUE, 100, 40, Instant::now()));
        assert!(out.contains("src/mem.c:5"), "{out}");
        assert!(out.find("◆ DEFINED") < out.find("→ USED IN"), "{out}");
    }

    #[test]
    fn several_definitions_can_be_stepped() {
        let defs = vec![
            def_view("y/a.go", 2, &["func add() {}"]),
            def_view("x/a.go", 7, &["func add(a int) {}"]),
        ];
        let mut s = focused("add", defs);
        let out = text(&draw_at(&s, &TRUE, 100, 40, Instant::now()));
        assert!(
            out.contains("‹ 1 of 2 ›") && out.contains("y/a.go:2"),
            "{out}"
        );
        press(&mut s, '.', Instant::now());
        let out = text(&draw_at(&s, &TRUE, 100, 40, Instant::now()));
        assert!(
            out.contains("‹ 2 of 2 ›") && out.contains("x/a.go:7"),
            "{out}"
        );
        press(&mut s, '.', Instant::now());
        assert_eq!(s.def_at, 1, "stops at the last");
        press(&mut s, ',', Instant::now());
        assert_eq!(s.def_at, 0);
        // The arrows are clickable too.
        let _ = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let next = s
            .hits
            .borrow()
            .actions
            .iter()
            .find(|(_, a)| *a == PanelAction::Next)
            .map(|(r, _)| *r)
            .expect("a Next action");
        click(&mut s, next.x, next.y);
        assert_eq!(s.def_at, 1);
    }

    #[test]
    fn outside_the_repo_message() {
        let s = focused("add", vec![]);
        let out = text(&draw_at(&s, &TRUE, 100, 40, Instant::now()));
        assert!(out.contains("Defined outside this repo"), "{out}");
        assert!(!out.contains("◆ DEFINED"), "{out}");
        assert!(out.contains("→ USED IN 2 PLACES"), "{out}");
    }

    #[test]
    fn long_definition_is_capped() {
        let lines: Vec<String> = (0..60).map(|i| format!("x{i}")).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let mut d = def_view("src/big.go", 1, &refs);
        d.last = 100;
        d.more = 40;
        let s = focused("add", vec![d]);
        let out = text(&draw_at(&s, &TRUE, 230, 80, Instant::now()));
        assert!(out.contains("40 more lines, click to open"), "{out}");
    }

    #[test]
    fn looking_state() {
        let mut s = colored();
        s.symbol = Some(SymbolFocus {
            name: "add".into(),
            pinned: true,
        });
        let out = text(&draw_at(&s, &TRUE, 100, 40, Instant::now()));
        assert!(out.contains("Looking..."), "{out}");
    }

    #[test]
    fn panel_hides_the_note_card_on_wide_screens_only() {
        let wide = |s: &State| text(&draw_at(s, &TRUE, 230, 40, Instant::now()));
        let plain = colored();
        assert!(wide(&plain).contains("copy could overflow"));
        let s = focused("add", one_def());
        let out = wide(&s);
        assert!(out.contains("◆ DEFINED"), "{out}");
        assert!(!out.contains("copy could overflow"), "{out}");
        // A narrow screen keeps the card above and the panel at the bottom.
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let out = text(&buf);
        assert!(
            out.contains("copy could overflow") && out.contains("◆ DEFINED"),
            "{out}"
        );
        assert!(row_y(&buf, "copy could overflow") < row_y(&buf, "◆ DEFINED"));
    }

    #[test]
    fn wheel_over_the_panel_scrolls_it_and_hover_there_is_ignored() {
        let mut s = focused("add", one_def());
        if let Some(sym) = s.symbols.get_mut("add") {
            for i in 0..60 {
                sym.uses.push(use_view("src/buf.c", 100 + i, "add(x)"));
            }
        }
        let _ = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let p = s.hits.borrow().panel.expect("panel rect");
        mouse(&mut s, MouseEventKind::ScrollDown, p.x + 3, p.y + 3);
        assert_eq!(s.panel_scroll, 3);
        assert_eq!(s.scroll, 0, "the diff did not move");
        let _ = draw_at(&s, &TRUE, 100, 40, Instant::now());
        // The pointer over the panel does not pick names from the code under it.
        s.symbol = None;
        let t0 = Instant::now();
        s.handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Moved,
                column: p.x + 3,
                row: p.y + 3,
                modifiers: KeyModifiers::NONE,
            },
            t0,
        );
        s.tick(t0 + Duration::from_secs(1));
        assert_eq!(s.symbol, None);
    }

    const GO: &str = "package x\nfunc add() {}\nfunc g() { add() }\n";

    fn open_file_view(s: &mut State, path: &str, line: u32, text: &str) {
        s.jump_to(path, line);
        s.on_resp(Resp::File(path.into(), Some(text.into())));
    }

    #[test]
    fn jump_into_a_diff_block_goes_there_and_esc_returns() {
        let mut s = colored();
        let t = Instant::now();
        s.jump_to("src/other.c", 2);
        assert_eq!((s.file, s.look.is_none()), (1, true));
        assert!(s.outbox.is_empty(), "no file needs fetching");
        s.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), t);
        assert_eq!((s.file, s.block), (0, 0));
        // Inside the same file, to another block.
        s.jump_to("src/buf.c", 82);
        assert_eq!((s.file, s.block), (0, 1));
        s.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), t);
        assert_eq!((s.file, s.block), (0, 0));
    }

    #[test]
    fn jump_to_a_file_outside_the_diff_opens_the_file_view() {
        let mut s = colored();
        s.jump_to("lib/util.go", 2);
        assert_eq!(
            s.outbox,
            vec![Req::File {
                path: "lib/util.go".into()
            }]
        );
        assert!(s.look.is_none(), "the view waits for the file");
        s.on_resp(Resp::File("lib/util.go".into(), Some(GO.into())));
        let l = s.look.as_ref().expect("file view");
        assert_eq!(
            (l.path.as_str(), l.target, l.lines.len()),
            ("lib/util.go", 2, 3)
        );
        let buf = draw_at(&s, &TRUE, 100, 30, Instant::now());
        let out = text(&buf);
        assert!(
            out.contains("lib/util.go") && out.contains("func add() {}"),
            "{out}"
        );
        // The target line is tinted, the others are not.
        let (x, y) = spot(&buf, "func add");
        assert_eq!(buf[(x, y)].bg, Color::Rgb(54, 48, 22));
        let (x, y) = spot(&buf, "package");
        assert_ne!(buf[(x, y)].bg, Color::Rgb(54, 48, 22));
        s.handle_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            Instant::now(),
        );
        assert!(s.look.is_none());
    }

    #[test]
    fn names_in_the_file_view_are_clickable() {
        let mut s = colored();
        open_file_view(&mut s, "lib/util.go", 2, GO);
        let buf = draw_at(&s, &TRUE, 100, 30, Instant::now());
        let (x, y) = spot(&buf, "g() { add()");
        let ax = x_in_row(&buf, y as usize, "add()");
        click(&mut s, ax + 1, y);
        assert_eq!(s.symbol.as_ref().map(|f| f.name.as_str()), Some("add"));
        assert_eq!(
            s.outbox.last(),
            Some(&Req::Symbol {
                name: "add".into(),
                near: "lib/util.go".into()
            })
        );
        let _ = x;
    }

    #[test]
    fn missing_file_changes_nothing() {
        let mut s = colored();
        s.jump_to("lib/gone.go", 1);
        s.on_resp(Resp::File("lib/gone.go".into(), None));
        assert!(s.look.is_none());
        assert_eq!((s.file, s.block, s.scroll), (0, 0, 0));
        // An answer nobody asked for is ignored.
        s.on_resp(Resp::File("lib/other.go".into(), Some(GO.into())));
        assert!(s.look.is_none());
    }

    #[test]
    fn file_view_scrolls_and_clamps() {
        let mut s = colored();
        let long: String = (1..=100).map(|i| format!("line{i}\n")).collect();
        open_file_view(&mut s, "lib/long.go", 50, &long);
        let start = s.look.as_ref().unwrap().scroll;
        assert!(start > 40 && start < 50, "target near the top: {start}");
        let _ = draw_at(&s, &TRUE, 100, 30, Instant::now());
        press(&mut s, 'j', Instant::now());
        assert_eq!(s.look.as_ref().unwrap().scroll, start + 1);
        let d = s.hits.borrow().diff;
        mouse(&mut s, MouseEventKind::ScrollDown, d.x + 2, d.y + 2);
        assert_eq!(s.look.as_ref().unwrap().scroll, start + 4);
        for _ in 0..500 {
            press(&mut s, 'j', Instant::now());
        }
        assert_eq!(
            s.look.as_ref().unwrap().scroll,
            99,
            "stops at the last line"
        );
        for _ in 0..500 {
            press(&mut s, 'k', Instant::now());
        }
        assert_eq!(s.look.as_ref().unwrap().scroll, 0);
        let out = text(&draw_at(&s, &TRUE, 100, 30, Instant::now()));
        assert!(out.contains("line1") && out.contains("line20"), "{out}");
    }

    #[test]
    fn file_motion_keys_leave_the_file_view() {
        let mut s = colored();
        open_file_view(&mut s, "lib/util.go", 2, GO);
        press(&mut s, ']', Instant::now());
        press(&mut s, 'f', Instant::now());
        assert!(s.look.is_none());
        assert_eq!(s.file, 1);
    }

    #[test]
    fn esc_goes_back_through_places_and_keeps_the_focus() {
        let mut s = focused("add", one_def());
        let _ = draw_at(&s, &TRUE, 100, 40, Instant::now());
        // Click the DEFINED header: src/lib.go is not in the diff.
        let r = s
            .hits
            .borrow()
            .actions
            .iter()
            .find(|(_, a)| matches!(a, PanelAction::Jump { path, .. } if path == "src/lib.go"))
            .map(|(r, _)| *r)
            .expect("a jump action");
        click(&mut s, r.x + 1, r.y);
        assert_eq!(
            s.outbox.last(),
            Some(&Req::File {
                path: "src/lib.go".into()
            })
        );
        s.on_resp(Resp::File(
            "src/lib.go".into(),
            Some("package x\n\n\n\n\n\n\n\n\nfunc add(a int) int {\n\treturn a\n}\n".into()),
        ));
        assert_eq!(s.look.as_ref().map(|l| l.target), Some(10));
        // A jump from the file view to a diff block stacks a second place.
        s.jump_to("src/buf.c", 41);
        assert!(s.look.is_none());
        s.handle_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            Instant::now(),
        );
        assert!(s.look.is_some(), "back to the file view");
        s.handle_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            Instant::now(),
        );
        assert!(s.look.is_none());
        assert_eq!((s.file, s.block), (0, 0));
        assert!(s.symbol.is_some(), "the focus stays while going back");
        // With nowhere to go back to, esc clears the focus.
        s.handle_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            Instant::now(),
        );
        assert!(s.symbol.is_none());
    }

    const PURPLE: Color = Color::Rgb(198, 120, 221);
    const ORANGE: Color = Color::Rgb(209, 154, 102);

    /// `focused()` with the roles set for the two files of the fixture.
    fn roles(buf_c: (bool, usize), other_c: (bool, usize)) -> State {
        use crate::nav::FileRole;
        let mut s = focused("add", one_def());
        let sym = s.symbols.get_mut("add").unwrap();
        sym.by_file.clear();
        for (p, (defines, uses)) in [("src/buf.c", buf_c), ("src/other.c", other_c)] {
            if defines || uses > 0 {
                sym.by_file.insert(p.into(), FileRole { defines, uses });
            }
        }
        s
    }

    #[test]
    fn defining_file_is_purple_with_a_mark() {
        let s = roles((false, 0), (true, 0));
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let y = row_y(&buf, "◆ other.c");
        let x = x_in_row(&buf, y, "other.c");
        assert_eq!(buf[(x, y as u16)].fg, PURPLE);
        assert!(!row_text(&buf, y).contains('→'));
    }

    #[test]
    fn using_file_is_orange_with_a_count() {
        let s = roles((false, 0), (false, 3));
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let y = row_y(&buf, "→3");
        let row = row_text(&buf, y);
        assert!(row.contains("other.c") && !row.contains('◆'), "{row}");
        let x = x_in_row(&buf, y, "other.c");
        assert_eq!(buf[(x, y as u16)].fg, ORANGE);
        let x = x_in_row(&buf, y, "→3");
        assert_eq!(buf[(x, y as u16)].fg, ORANGE);
    }

    #[test]
    fn both_roles_show_purple_and_both_marks() {
        let s = roles((false, 0), (true, 2));
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let y = row_y(&buf, "◆ other.c");
        let row = row_text(&buf, y);
        assert!(row.contains("→2"), "{row}");
        let x = x_in_row(&buf, y, "other.c");
        assert_eq!(buf[(x, y as u16)].fg, PURPLE);
    }

    #[test]
    fn unrelated_files_look_as_before() {
        let s = roles((false, 0), (true, 0));
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let y = row_y(&buf, "> buf.c");
        let row = row_text(&buf, y);
        assert!(!row.contains('◆') && !row.contains('→'), "{row}");
        let x = x_in_row(&buf, y, "buf.c");
        assert_ne!(buf[(x, y as u16)].fg, PURPLE);
        assert_ne!(buf[(x, y as u16)].fg, ORANGE);
        // And with no focus at all nothing is marked.
        let out = text(&draw_at(&colored(), &TRUE, 100, 40, Instant::now()));
        assert!(!out.contains('◆') && !out.contains("→"), "{out}");
    }

    #[test]
    fn title_takes_the_role_color() {
        // The file on screen (src/buf.c) uses the name.
        let s = roles((false, 2), (false, 0));
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let y = row_y(&buf, "→2 src/buf.c");
        let x = x_in_row(&buf, y, "src/buf.c");
        assert_eq!(buf[(x, y as u16)].fg, ORANGE);
        // It defines the name: purple with a mark.
        let s = roles((true, 0), (false, 0));
        let buf = draw_at(&s, &TRUE, 100, 40, Instant::now());
        let y = row_y(&buf, "◆ src/buf.c");
        let x = x_in_row(&buf, y, "src/buf.c");
        assert_eq!(buf[(x, y as u16)].fg, PURPLE);
    }

    #[test]
    fn plain_terminal_uses_basic_colors_and_keeps_marks() {
        let s = roles((false, 0), (true, 1));
        let buf = draw_at(&s, &PLAIN, 100, 40, Instant::now());
        let y = row_y(&buf, "◆ other.c");
        assert!(row_text(&buf, y).contains("→1"));
        let x = x_in_row(&buf, y, "other.c");
        assert_eq!(buf[(x, y as u16)].fg, Color::Magenta);
        let s = roles((false, 0), (false, 1));
        let buf = draw_at(&s, &PLAIN, 100, 40, Instant::now());
        let y = row_y(&buf, "→1");
        let x = x_in_row(&buf, y, "other.c");
        assert_eq!(buf[(x, y as u16)].fg, Color::Yellow);
    }

    #[test]
    fn mouse_everywhere_never_panics() {
        let kinds = [
            MouseEventKind::Moved,
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Down(MouseButton::Right),
            MouseEventKind::Up(MouseButton::Left),
            MouseEventKind::Drag(MouseButton::Left),
            MouseEventKind::ScrollDown,
            MouseEventKind::ScrollUp,
        ];
        let make: [fn() -> State; 4] = [
            colored,
            || focused("add", one_def()),
            || {
                let mut s = colored();
                s.jump_to("lib/util.go", 2);
                s.on_resp(Resp::File("lib/util.go".into(), Some(GO.into())));
                s
            },
            || {
                let mut s = colored();
                press(&mut s, 'p', Instant::now());
                s
            },
        ];
        for build in make {
            for (w, h) in [(100u16, 30u16), (220, 40), (60, 12)] {
                let mut s = build();
                let t0 = Instant::now();
                for row in (0..h + 3).step_by(3) {
                    let _ = draw_at(&s, &TRUE, w, h, t0);
                    for col in (0..w + 5).step_by(7) {
                        for kind in kinds {
                            s.handle_mouse(
                                MouseEvent {
                                    kind,
                                    column: col,
                                    row,
                                    modifiers: KeyModifiers::NONE,
                                },
                                t0,
                            );
                        }
                        s.tick(t0 + Duration::from_secs(1));
                    }
                }
            }
        }
    }

    #[test]
    fn wide_text_in_cards_is_not_cut_off() {
        let reason = "これは日本語のとても長い理由です".repeat(4);
        let notes = crate::notes::parse(&NOTES.replace("copy could overflow", &reason)).unwrap();
        let v = build_view(Some(&notes), &crate::unidiff::parse(DIFF));
        let out = text(&draw(&State::new(v, true, 300), &TRUE));
        let cjk = |s: &str| s.chars().filter(|c| *c > '\u{3000}').collect::<String>();
        assert_eq!(cjk(&out), cjk(&reason), "{out}");
    }
}
