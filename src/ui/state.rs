//! Keys, selection, flip and jumps. No drawing here.

use crate::blockview::Row;
use crate::nav::{Symbol, clickable, name_at};
use crate::syntax::{LineColors, Run, color_lines, lang_for};
use crate::ui::lookup::{Req, Resp};
use crate::ui::render::{cols, show};
use crate::ui::view::{Step, View};
use crate::worddiff::WordOp;
use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Files,
    Diff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

/// How a changed row shows during Play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowPlay {
    Before,
    After,
    /// Being typed: this many characters of its change are done.
    Typing(usize),
}

/// The file view colors files up to this many lines.
const MAX_COLOR_LINES: usize = 5000;

/// How long the pointer must rest on a name before its panel opens.
const HOVER_REST: Duration = Duration::from_millis(250);

/// The story card shows this long before typing starts.
const CARD_DELAY: Duration = Duration::from_millis(700);
const MS_PER_CHAR: u64 = 20;
const STEP_MIN_MS: u64 = 400;
const STEP_MAX_MS: u64 = 3000;

/// Characters to type for a row: old changed words to erase plus new
/// ones to type; a whole added or removed line.
pub fn row_cost(row: &Row) -> usize {
    match row {
        Row::Context { .. } => 0,
        Row::Added { text, .. } | Row::Removed { text, .. } => text.chars().count(),
        Row::Changed { ops, .. } => ops
            .iter()
            .map(|o| match o {
                WordOp::Same(_) => 0,
                WordOp::Del(t) | WordOp::Ins(t) => t.chars().count(),
            })
            .sum(),
    }
}

/// What the last frame drew, so the mouse knows what it points at.
#[derive(Debug, Clone, Default)]
pub struct HitMap {
    /// The file list and the diff, inside their borders.
    pub list: Rect,
    pub diff: Rect,
    /// One rect per visible file entry (both of its lines), with the file index.
    pub files: Vec<(Rect, usize)>,
    /// Every drawn code row in the diff (not recorded during Play).
    pub rows: Vec<RowHit>,
    /// The definition panel, when it is open, and what can be clicked in it.
    pub panel: Option<Rect>,
    pub actions: Vec<(Rect, PanelAction)>,
}

/// A whole file shown in the diff box, for a jump to code that is not in the
/// diff. Always the "after" side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub path: String,
    pub lines: Vec<String>,
    pub runs: LineColors,
    /// The line that was jumped to (1-based); it is tinted.
    pub target: u32,
    /// The last tinted line: `target` for a jump, the step's last line in Play.
    pub end: u32,
    /// The first line shown (0-based).
    pub scroll: usize,
}

/// A place `esc` can return to: a spot in the diff, or a file view.
#[derive(Debug, Clone)]
enum Place {
    Diff {
        file: usize,
        block: usize,
        scroll: usize,
    },
    Look(Look),
}

/// Something to click in the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelAction {
    /// Go to this place in the review pane.
    Jump {
        path: String,
        line: u32,
    },
    /// The previous or next of several definitions.
    Prev,
    Next,
}

/// One drawn code row, so a screen cell can be mapped back to a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowHit {
    pub y: u16,
    /// The first screen column of the code (after the line number gutter).
    pub x: u16,
    pub file: usize,
    /// The row shows the old text (a removed row, or Before).
    pub old: bool,
    pub line: u32,
    /// The raw text of the line, as in the file.
    pub text: String,
    pub runs: Vec<Run>,
}

/// The name under the pointer, and where it is on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameHit {
    pub name: String,
    pub y: u16,
    pub x0: u16,
    pub x1: u16,
}

/// The symbol the owner looks at: hovered (not pinned) or clicked (pinned).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolFocus {
    pub name: String,
    pub pinned: bool,
}

fn inside(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
}

pub struct Play {
    pub at: usize,
    started: Instant,
    /// The owner pressed a key to finish typing now.
    skip: bool,
    /// (file, block, row) to the step that owns it.
    owner: HashMap<(usize, usize, usize), usize>,
}

/// The story map popup: which step the cursor is on.
pub struct MapState {
    pub cursor: usize,
}

pub struct State {
    /// Set while the story is playing.
    pub play: Option<Play>,
    /// Set while the story map is open.
    pub map: Option<MapState>,
    pub view: View,
    pub file: usize,
    pub block: usize,
    pub focus: Focus,
    pub scroll: usize,
    pub glossary: bool,
    pub quit: bool,
    /// Set by the drawing code: how far the diff can scroll from this block.
    pub max_scroll: Cell<usize>,
    /// Set by the drawing code: the line each block of this file starts on.
    pub block_starts: RefCell<Vec<usize>>,
    /// Set by the drawing code: the file line at the top of the diff, and
    /// the largest it can be.
    pub top: Cell<usize>,
    pub max_top: Cell<usize>,
    /// Set by the drawing code: where things are on screen.
    pub hits: RefCell<HitMap>,
    /// Requests for the lookup worker; the event loop sends and empties it.
    pub outbox: Vec<Req>,
    /// Answers for names we looked up, by name.
    pub symbols: HashMap<String, Symbol>,
    asked: HashSet<String>,
    /// The focused name, if any.
    pub symbol: Option<SymbolFocus>,
    /// The file view, when a jump went to a file that is not in the diff.
    pub look: Option<Look>,
    /// A jump waiting for its file: path, first and last line.
    pending_jump: Option<(String, u32, u32)>,
    /// Which of several definitions the panel shows.
    pub def_at: usize,
    /// How far the panel is scrolled, and how far it can be (set by drawing).
    pub panel_scroll: usize,
    pub panel_max: Cell<usize>,
    /// Where the pointer rests: column, row, since when, and whether the
    /// rest already opened a focus.
    hover: Option<(u16, u16, Instant, bool)>,
    animate: bool,
    flip_ms: u64,
    pending: Option<char>,
    sides: HashMap<(usize, usize), Side>,
    classic: HashSet<(usize, usize)>,
    flip_started: Option<Instant>,
    jumps: Vec<Place>,
}

impl State {
    pub fn new(view: View, animate: bool, flip_ms: u64) -> State {
        State {
            play: None,
            map: None,
            view,
            file: 0,
            block: 0,
            focus: Focus::Diff,
            scroll: 0,
            glossary: false,
            quit: false,
            max_scroll: Cell::new(usize::MAX),
            block_starts: RefCell::new(Vec::new()),
            top: Cell::new(0),
            max_top: Cell::new(0),
            hits: RefCell::new(HitMap::default()),
            outbox: Vec::new(),
            symbols: HashMap::new(),
            asked: HashSet::new(),
            symbol: None,
            look: None,
            pending_jump: None,
            def_at: 0,
            panel_scroll: 0,
            panel_max: Cell::new(0),
            hover: None,
            animate,
            flip_ms,
            pending: None,
            sides: HashMap::new(),
            classic: HashSet::new(),
            flip_started: None,
            jumps: Vec::new(),
        }
    }

    pub fn side(&self, file: usize, block: usize) -> Side {
        self.sides
            .get(&(file, block))
            .copied()
            .unwrap_or(Side::After)
    }

    pub fn classic(&self, file: usize, block: usize) -> bool {
        self.classic.contains(&(file, block))
    }

    /// 0.0 to 1.0 while a flip is moving, `None` when idle or animation is off.
    pub fn flip_progress(&self, now: Instant) -> Option<f32> {
        if !self.animate || self.flip_ms == 0 {
            return None;
        }
        let started = self.flip_started?;
        let p = now.saturating_duration_since(started).as_secs_f32()
            / Duration::from_millis(self.flip_ms).as_secs_f32();
        (p < 1.0).then_some(p)
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.flip_progress(now).is_some() || (self.play.is_some() && !self.step_done(now))
    }

    fn step(&self) -> Option<&Step> {
        self.view.story.get(self.play.as_ref()?.at)
    }

    fn row(&self, file: usize, block: usize, row: usize) -> Option<&Row> {
        self.view.files.get(file)?.blocks.get(block)?.rows.get(row)
    }

    fn step_cost(&self, st: &Step) -> usize {
        let Some(fi) = st.file else { return 0 };
        st.rows
            .iter()
            .filter_map(|&(b, r)| self.row(fi, b, r))
            .map(row_cost)
            .sum()
    }

    /// Characters typed so far in the current step.
    fn typed(&self, now: Instant) -> usize {
        let (Some(play), Some(st)) = (&self.play, self.step()) else {
            return 0;
        };
        let cost = self.step_cost(st);
        if play.skip || !self.animate {
            return cost;
        }
        let ms = (cost as u64 * MS_PER_CHAR).clamp(STEP_MIN_MS, STEP_MAX_MS);
        let t = now
            .saturating_duration_since(play.started)
            .saturating_sub(CARD_DELAY)
            .as_millis() as u64;
        ((cost as u64 * t) / ms).min(cost as u64) as usize
    }

    /// The walk is on code outside the diff, so there is no diff to draw.
    pub fn awaiting_step_file(&self) -> bool {
        self.step().is_some_and(|st| st.rows.is_empty())
    }

    /// Is the current step fully typed?
    pub fn step_done(&self, now: Instant) -> bool {
        self.step()
            .is_none_or(|st| self.typed(now) >= self.step_cost(st))
    }

    /// How a row shows during Play. `None` when not playing.
    pub fn row_play(&self, file: usize, block: usize, row: usize, now: Instant) -> Option<RowPlay> {
        let play = self.play.as_ref()?;
        let Some(&owner) = play.owner.get(&(file, block, row)) else {
            return Some(RowPlay::After);
        };
        if owner < play.at {
            return Some(RowPlay::After);
        }
        if owner > play.at {
            return Some(RowPlay::Before);
        }
        let st = self.step()?;
        let budget = self.typed(now);
        let mut start = 0;
        for &(b, r) in &st.rows {
            let cost = self.row(file, b, r).map_or(0, row_cost);
            if (b, r) == (block, row) {
                return Some(if budget <= start {
                    RowPlay::Before
                } else if budget >= start + cost {
                    RowPlay::After
                } else {
                    RowPlay::Typing(budget - start)
                });
            }
            start += cost;
        }
        Some(RowPlay::After)
    }

    /// Start the story from step 1.
    pub fn start_play(&mut self, now: Instant) {
        if self.view.story.is_empty() {
            return;
        }
        let mut owner = HashMap::new();
        for (i, st) in self.view.story.iter().enumerate() {
            if let Some(fi) = st.file {
                for &(b, r) in &st.rows {
                    owner.entry((fi, b, r)).or_insert(i);
                }
            }
        }
        self.play = Some(Play {
            at: 0,
            started: now,
            skip: false,
            owner,
        });
        self.enter_step(0, now);
    }

    /// Go to step `i`: move to its first row and type it again.
    fn enter_step(&mut self, i: usize, now: Instant) {
        let Some(play) = self.play.as_mut() else {
            return;
        };
        play.at = i;
        play.started = now;
        play.skip = false;
        let Some(st) = self.view.story.get(i) else {
            return;
        };
        self.pending_jump = None;
        if let (Some(fi), Some(&(bi, ri))) = (st.file, st.rows.first()) {
            let changes = self
                .view
                .files
                .get(fi)
                .and_then(|f| f.blocks.get(bi))
                .is_some_and(|b| !b.summary.is_empty());
            self.go(fi, bi);
            // Block head, the Changes row, then the rows; keep 2 above.
            self.scroll = (1 + usize::from(changes) + ri).saturating_sub(2);
        } else {
            // Code that did not change: show the file itself.
            let (path, (first, last)) = (st.path.clone(), st.lines);
            self.look = None;
            self.pending_jump = Some((path.clone(), first, last));
            self.outbox.push(Req::File { path });
        }
    }

    /// Open the story map, with the cursor on the step that plays (or the first).
    pub fn open_map(&mut self) {
        if self.view.story.is_empty() {
            return;
        }
        let at = self.play.as_ref().map_or(0, |p| p.at);
        self.map = Some(MapState {
            cursor: at.min(self.view.story.len() - 1),
        });
    }

    /// Keys while the story map is open.
    fn map_key(&mut self, code: KeyCode, now: Instant) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let last = self.view.story.len().saturating_sub(1);
        match code {
            KeyCode::Esc | KeyCode::Char('m') => self.map = None,
            KeyCode::Char('j') | KeyCode::Down => map.cursor = (map.cursor + 1).min(last),
            KeyCode::Char('k') | KeyCode::Up => map.cursor = map.cursor.saturating_sub(1),
            KeyCode::Enter => {
                let at = map.cursor;
                self.map = None;
                if self.play.is_none() {
                    self.start_play(now);
                }
                self.enter_step(at, now);
            }
            KeyCode::Char('q') => self.quit = true,
            _ => {}
        }
    }

    /// Keys while the story plays.
    fn play_key(&mut self, code: KeyCode, now: Instant) {
        let Some(at) = self.play.as_ref().map(|p| p.at) else {
            return;
        };
        let last = self.view.story.len().saturating_sub(1);
        match code {
            KeyCode::Char(' ' | 'n') | KeyCode::Right => {
                if !self.step_done(now) {
                    if let Some(p) = self.play.as_mut() {
                        p.skip = true;
                    }
                } else if at < last {
                    self.enter_step(at + 1, now);
                }
            }
            KeyCode::Char('b') | KeyCode::Left => self.enter_step(at.saturating_sub(1), now),
            KeyCode::Char('r') => self.enter_step(at, now),
            KeyCode::Esc | KeyCode::Char('p') => {
                self.play = None;
                self.look = None;
                self.pending_jump = None;
            }
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('w') => self.glossary = !self.glossary,
            KeyCode::Char('m') => self.open_map(),
            KeyCode::Char('j') | KeyCode::Down => self.scroll_by(true),
            KeyCode::Char('k') | KeyCode::Up => self.scroll_by(false),
            _ => {}
        }
    }

    /// Blocks that the current block's `see` items point into.
    pub fn jump_targets(&self) -> Vec<(usize, usize)> {
        let Some(note) = self
            .view
            .files
            .get(self.file)
            .and_then(|f| f.blocks.get(self.block))
            .and_then(|b| b.note.as_ref())
        else {
            return Vec::new();
        };
        note.note
            .see
            .iter()
            .filter_map(|s| self.locate(s))
            .collect()
    }

    pub fn locate(&self, place: &str) -> Option<(usize, usize)> {
        let (file, line) = place.rsplit_once(':')?;
        let line: u32 = line.trim().parse().ok()?;
        self.view.files.iter().enumerate().find_map(|(fi, f)| {
            (f.path == file).then(|| {
                f.blocks
                    .iter()
                    .position(|b| {
                        b.new_span != (0, 0) && (b.new_span.0..=b.new_span.1).contains(&line)
                    })
                    .map(|bi| (fi, bi))
            })?
        })
    }

    fn go(&mut self, file: usize, block: usize) {
        if file != self.file {
            // Block starts belong to the old file until the next draw.
            self.block_starts.borrow_mut().clear();
        }
        self.file = file;
        self.block = block;
        self.scroll = 0;
        self.look = None;
    }

    fn jump(&mut self, n: usize) {
        if let Some(&(f, b)) = self.jump_targets().get(n) {
            let here = self.here();
            self.jumps.push(here);
            self.go(f, b);
        }
    }

    /// Where we are now, to come back to.
    fn here(&self) -> Place {
        match &self.look {
            Some(l) => Place::Look(l.clone()),
            None => Place::Diff {
                file: self.file,
                block: self.block,
                scroll: self.scroll,
            },
        }
    }

    fn restore(&mut self, p: Place) {
        match p {
            Place::Look(l) => self.look = Some(l),
            Place::Diff {
                file,
                block,
                scroll,
            } => {
                self.go(file, block);
                self.scroll = scroll;
            }
        }
    }

    /// Store syntax colors the worker made for one file.
    pub fn set_colors(&mut self, file: usize, c: crate::ui::colors::FileColors) {
        if let Some(f) = self.view.files.get_mut(file) {
            f.colors = Some(c);
        }
    }

    /// Scroll one line. The block at the top of the diff becomes the
    /// current one, so `space`, `d` and `enter` act on what you see.
    /// At the bottom, where nothing more can scroll, `j` and `k` step the
    /// current block through the blocks still on screen.
    fn scroll_by(&mut self, down: bool) {
        if let Some(l) = self.look.as_mut() {
            l.scroll = if down {
                (l.scroll + 1).min(l.lines.len().saturating_sub(1))
            } else {
                l.scroll.saturating_sub(1)
            };
            return;
        }
        let starts = self.block_starts.borrow().clone();
        if starts.is_empty() {
            // Nothing drawn yet: plain scrolling.
            self.scroll = if down {
                (self.scroll + 1)
                    .min(self.max_scroll.get())
                    .max(self.scroll)
            } else {
                self.scroll.saturating_sub(1)
            };
            return;
        }
        let (top, max) = (self.top.get(), self.max_top.get());
        let at = |line: usize| starts.iter().rposition(|&s| s <= line).unwrap_or(0);
        let (block, line) = if down {
            if top < max {
                (at(top + 1), top + 1)
            } else if self.block + 1 < starts.len() {
                (self.block + 1, top)
            } else {
                return;
            }
        } else if self.block > 0 && starts[self.block] > top {
            (self.block - 1, top)
        } else if top > 0 {
            (at(top - 1), top - 1)
        } else {
            return;
        };
        self.block = block;
        self.scroll = line.saturating_sub(starts[block]);
        // Several steps can come before the next draw (a wheel notch is 3).
        self.top.set(line);
    }

    fn flip(&mut self, now: Instant) {
        if self
            .view
            .files
            .get(self.file)
            .and_then(|f| f.blocks.get(self.block))
            .is_none()
        {
            return;
        }
        let key = (self.file, self.block);
        let next = match self.side(key.0, key.1) {
            Side::After => Side::Before,
            Side::Before => Side::After,
        };
        self.sides.insert(key, next);
        self.flip_started = Some(now);
    }

    /// Ask the worker for `name`, once. `near` is the file that was clicked.
    pub fn request_symbol(&mut self, name: &str, near: &str) {
        if self.symbols.contains_key(name) || !self.asked.insert(name.to_string()) {
            return;
        }
        self.outbox.push(Req::Symbol {
            name: name.to_string(),
            near: near.to_string(),
        });
    }

    /// Is an answer from the worker still on its way?
    pub fn waiting(&self) -> bool {
        !self.outbox.is_empty()
            || self.pending_jump.is_some()
            || self.asked.iter().any(|n| !self.symbols.contains_key(n))
    }

    /// An answer from the worker.
    pub fn on_resp(&mut self, r: Resp) {
        match r {
            Resp::Symbol(name, sym) => {
                self.symbols.insert(name, sym);
            }
            Resp::File(path, text) => {
                // Only an answer to the jump we are waiting for counts.
                let Some((_, line, end)) = self.pending_jump.take_if(|(p, ..)| *p == path) else {
                    return;
                };
                let Some(text) = text else { return };
                let first = text.lines().next().unwrap_or("");
                let lines: Vec<String> = text.lines().map(str::to_string).collect();
                // This runs on the screen thread, so a huge file stays plain.
                let runs = lang_for(&path, first)
                    .filter(|_| lines.len() <= MAX_COLOR_LINES)
                    .and_then(|lang| color_lines(lang, &text, &[(1, lines.len().max(1) as u32)]))
                    .unwrap_or_default();
                let scroll = (line as usize)
                    .saturating_sub(4)
                    .min(lines.len().saturating_sub(1));
                // A step of the walk is not a jump: there is nothing to go back to.
                if self.play.is_none() {
                    let here = self.here();
                    self.jumps.push(here);
                }
                self.look = Some(Look {
                    path,
                    lines,
                    runs,
                    target: line,
                    end,
                    scroll,
                });
            }
        }
    }

    /// The name under screen cell (`col`, `row`), with its columns.
    fn name_hit(&self, col: u16, row: u16) -> Option<NameHit> {
        let h = self.hits.borrow();
        if h.panel.is_some_and(|p| inside(p, col, row)) {
            return None;
        }
        let r = h.rows.iter().find(|r| r.y == row)?;
        if col < r.x {
            return None;
        }
        let off = (col - r.x) as usize;
        let text: String = r.text.chars().take(400).collect();
        // The character drawn at display column `off`: `show` expands tabs
        // and drops control characters.
        let mut idx = None;
        let mut prev = 0;
        for (i, (b, c)) in text.char_indices().enumerate() {
            let upto = cols(&show(&text[..b + c.len_utf8()]));
            if prev <= off && off < upto {
                idx = Some(i);
                break;
            }
            prev = upto;
        }
        let (s, e) = name_at(&text, idx?)?;
        if !clickable(&r.runs, s, e) {
            return None;
        }
        Some(NameHit {
            name: text[s..e].to_string(),
            y: r.y,
            x0: r.x + cols(&show(&text[..s])) as u16,
            x1: r.x + cols(&show(&text[..e])) as u16,
        })
    }

    /// Focus `name`: ask for it (once) and start its panel from the top.
    fn focus(&mut self, name: String, pinned: bool) {
        let near = self.near();
        self.request_symbol(&name, &near);
        if self.symbol.as_ref().map(|f| f.name.as_str()) != Some(name.as_str()) {
            self.def_at = 0;
            self.panel_scroll = 0;
        }
        self.symbol = Some(SymbolFocus { name, pinned });
    }

    /// Go to `path:line` in the review pane: to the diff block that holds
    /// the line, or else to a view of the whole file (asked from the worker).
    pub fn jump_to(&mut self, path: &str, line: u32) {
        let found = self
            .view
            .files
            .iter()
            .enumerate()
            .find(|(_, f)| f.path == path)
            .and_then(|(fi, f)| {
                f.blocks
                    .iter()
                    .position(|b| {
                        b.new_span != (0, 0) && (b.new_span.0..=b.new_span.1).contains(&line)
                    })
                    .map(|bi| (fi, bi))
            });
        if let Some((fi, bi)) = found {
            let here = self.here();
            self.jumps.push(here);
            self.go(fi, bi);
            // Block head, the Changes row, then the rows: keep the row near the top.
            let b = &self.view.files[fi].blocks[bi];
            let new_no = |r: &Row| match r {
                Row::Context { new_no, .. }
                | Row::Added { new_no, .. }
                | Row::Changed { new_no, .. } => *new_no,
                Row::Removed { .. } => None,
            };
            let ri = b
                .rows
                .iter()
                .position(|r| new_no(r) == Some(line))
                .unwrap_or(0);
            self.scroll = (1 + usize::from(!b.summary.is_empty()) + ri).saturating_sub(2);
            return;
        }
        self.pending_jump = Some((path.to_string(), line, line));
        self.outbox.push(Req::File {
            path: path.to_string(),
        });
    }

    /// Step through several definitions.
    fn step_def(&mut self, forward: bool) {
        let n = self
            .symbol
            .as_ref()
            .and_then(|f| self.symbols.get(&f.name))
            .map_or(0, |s| s.defs.len());
        if n == 0 {
            return;
        }
        self.def_at = if forward {
            (self.def_at + 1).min(n - 1)
        } else {
            self.def_at.saturating_sub(1)
        };
        self.panel_scroll = 0;
    }

    /// The name the pointer rests on, if any.
    pub fn hovered_name(&self) -> Option<NameHit> {
        let (c, r, _, _) = self.hover?;
        self.name_hit(c, r)
    }

    /// The file the clicked code belongs to.
    fn near(&self) -> String {
        if let Some(l) = &self.look {
            return l.path.clone();
        }
        self.view
            .files
            .get(self.file)
            .map(|f| f.path.clone())
            .unwrap_or_default()
    }

    /// Time left until a resting pointer opens a focus, if one is pending.
    pub fn hover_due(&self, now: Instant) -> Option<Duration> {
        let (_, _, since, fired) = self.hover?;
        (!fired).then(|| HOVER_REST.saturating_sub(now.saturating_duration_since(since)))
    }

    /// The pointer has rested long enough: open an unpinned focus.
    pub fn tick(&mut self, now: Instant) {
        let Some((c, r, since, false)) = self.hover else {
            return;
        };
        if now.saturating_duration_since(since) < HOVER_REST {
            return;
        }
        self.hover = Some((c, r, since, true));
        if self.play.is_some()
            || self.glossary
            || self.map.is_some()
            || self.symbol.as_ref().is_some_and(|f| f.pinned)
        {
            return;
        }
        if let Some(h) = self.name_hit(c, r) {
            self.focus(h.name, false);
        }
    }

    pub fn handle_mouse(&mut self, ev: MouseEvent, now: Instant) {
        if self.map.is_some() {
            return;
        }
        let (col, row) = (ev.column, ev.row);
        let (list, diff) = {
            let h = self.hits.borrow();
            (h.list, h.diff)
        };
        match ev.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let down = ev.kind == MouseEventKind::ScrollDown;
                let panel = self.hits.borrow().panel;
                if panel.is_some_and(|p| inside(p, col, row)) {
                    self.panel_scroll = if down {
                        (self.panel_scroll + 3).min(self.panel_max.get())
                    } else {
                        self.panel_scroll.saturating_sub(3)
                    };
                } else if inside(diff, col, row) {
                    for _ in 0..3 {
                        self.scroll_by(down);
                    }
                } else if inside(list, col, row) {
                    if down && self.file + 1 < self.view.files.len() {
                        self.go(self.file + 1, 0);
                    } else if !down && self.file > 0 {
                        self.go(self.file - 1, 0);
                    }
                }
            }
            // While Play runs or the words popup is open, only the wheel works.
            _ if self.play.is_some() || self.glossary => {}
            MouseEventKind::Moved => {
                if self.hover.map(|h| (h.0, h.1)) != Some((col, row)) {
                    self.hover = Some((col, row, now, false));
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if inside(diff, col, row) {
                    let panel = self.hits.borrow().panel;
                    if panel.is_some_and(|p| inside(p, col, row)) {
                        let act = self
                            .hits
                            .borrow()
                            .actions
                            .iter()
                            .find(|(r, _)| inside(*r, col, row))
                            .map(|(_, a)| a.clone());
                        match act {
                            Some(PanelAction::Prev) => self.step_def(false),
                            Some(PanelAction::Next) => self.step_def(true),
                            Some(PanelAction::Jump { path, line }) => self.jump_to(&path, line),
                            None => {}
                        }
                        return;
                    }
                    match self.name_hit(col, row) {
                        Some(h) => self.focus(h.name, true),
                        None => self.symbol = None,
                    }
                    return;
                }
                let hit = self
                    .hits
                    .borrow()
                    .files
                    .iter()
                    .find(|(r, _)| inside(*r, col, row))
                    .map(|(_, i)| *i);
                if let Some(i) = hit.filter(|i| *i < self.view.files.len()) {
                    self.go(i, 0);
                }
            }
            _ => {}
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, now: Instant) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            if key.code == KeyCode::Char('c') {
                self.quit = true;
            }
            return;
        }
        if self.map.is_some() {
            self.map_key(key.code, now);
            return;
        }
        if self.play.is_some() {
            if self.glossary && key.code == KeyCode::Esc {
                self.glossary = false;
            } else {
                self.play_key(key.code, now);
            }
            return;
        }
        if let (Some(p), KeyCode::Char(c)) = (self.pending.take(), key.code) {
            let nfiles = self.view.files.len();
            let nblocks = self.view.files.get(self.file).map_or(0, |f| f.blocks.len());
            match (p, c) {
                (']', 'f') => {
                    if self.file + 1 < nfiles {
                        self.go(self.file + 1, 0);
                    }
                    return;
                }
                ('[', 'f') => {
                    if self.file > 0 {
                        self.go(self.file - 1, 0);
                    }
                    return;
                }
                (']', 'b') => {
                    if self.block + 1 < nblocks {
                        self.go(self.file, self.block + 1);
                    }
                    return;
                }
                ('[', 'b') => {
                    if self.block > 0 {
                        self.go(self.file, self.block - 1);
                    }
                    return;
                }
                _ => {}
            }
        }
        match key.code {
            KeyCode::Char(c @ (']' | '[')) => self.pending = Some(c),
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('w') => self.glossary = !self.glossary,
            KeyCode::Char(' ') => self.flip(now),
            KeyCode::Char('p') => self.start_play(now),
            KeyCode::Char('m') => self.open_map(),
            KeyCode::Char(',') if self.symbol.is_some() => self.step_def(false),
            KeyCode::Char('.') if self.symbol.is_some() => self.step_def(true),
            KeyCode::Char('d') => {
                let k = (self.file, self.block);
                if !self.classic.remove(&k) {
                    self.classic.insert(k);
                }
            }
            // With one file the list is hidden, so there is nothing to switch to.
            KeyCode::Tab if self.view.files.len() > 1 => {
                self.focus = match self.focus {
                    Focus::Files => Focus::Diff,
                    Focus::Diff => Focus::Files,
                };
            }
            KeyCode::Char('j') | KeyCode::Down => match self.focus {
                Focus::Diff => self.scroll_by(true),
                Focus::Files if self.file + 1 < self.view.files.len() => self.go(self.file + 1, 0),
                Focus::Files => {}
            },
            KeyCode::Char('k') | KeyCode::Up => match self.focus {
                Focus::Diff => self.scroll_by(false),
                Focus::Files if self.file > 0 => self.go(self.file - 1, 0),
                Focus::Files => {}
            },
            KeyCode::Enter => self.jump(0),
            KeyCode::Char(c @ '1'..='9') => self.jump(c as usize - '1' as usize),
            KeyCode::Esc => {
                if self.glossary {
                    self.glossary = false;
                } else if let Some(p) = self.jumps.pop() {
                    // Going back keeps the focus.
                    self.restore(p);
                } else if self.symbol.is_some() {
                    self.symbol = None;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::view::testutil::view;
    use crate::ui::view::{View, build_view};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use std::time::{Duration, Instant};

    fn press(s: &mut State, c: char, now: Instant) {
        s.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE), now);
    }

    fn code(s: &mut State, k: KeyCode, now: Instant) {
        s.handle_key(KeyEvent::new(k, KeyModifiers::NONE), now);
    }

    fn state() -> State {
        State::new(view(), true, 300)
    }

    #[test]
    fn j_k_scroll_and_clamp() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, 'k', t);
        assert_eq!(s.scroll, 0);
        press(&mut s, 'j', t);
        press(&mut s, 'j', t);
        assert_eq!(s.scroll, 2);
        press(&mut s, 'k', t);
        assert_eq!(s.scroll, 1);
    }

    #[test]
    fn ctrl_c_quits_and_other_ctrl_keys_do_nothing() {
        let (mut s, t) = (state(), Instant::now());
        s.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL), t);
        s.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL), t);
        assert_eq!(s.scroll, 0);
        assert!(!s.classic(0, 0));
        s.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL), t);
        assert!(s.quit);
    }

    fn key(s: &mut State, code: KeyCode, now: Instant) {
        s.handle_key(KeyEvent::new(code, KeyModifiers::NONE), now);
    }

    #[test]
    fn m_opens_and_closes_the_map() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, 'm', t);
        assert_eq!(s.map.as_ref().map(|m| m.cursor), Some(0));
        press(&mut s, 'm', t);
        assert!(s.map.is_none());
    }

    #[test]
    fn m_does_nothing_without_a_story() {
        let mut v = view();
        v.story.clear();
        v.links.clear();
        let (mut s, t) = (State::new(v, true, 300), Instant::now());
        press(&mut s, 'm', t);
        assert!(s.map.is_none());
    }

    #[test]
    fn map_cursor_moves_and_is_clamped() {
        let (mut s, t) = (state(), Instant::now());
        let last = s.view.story.len() - 1;
        press(&mut s, 'm', t);
        for _ in 0..last + 3 {
            press(&mut s, 'j', t);
        }
        assert_eq!(s.map.as_ref().unwrap().cursor, last);
        code(&mut s, KeyCode::Up, t);
        assert_eq!(s.map.as_ref().unwrap().cursor, last - 1);
        for _ in 0..last + 3 {
            press(&mut s, 'k', t);
        }
        assert_eq!(s.map.as_ref().unwrap().cursor, 0);
    }

    #[test]
    fn enter_in_the_map_starts_play_at_that_step() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, 'm', t);
        press(&mut s, 'j', t);
        code(&mut s, KeyCode::Enter, t);
        assert!(s.map.is_none());
        assert_eq!(s.play.as_ref().map(|p| p.at), Some(1));
    }

    #[test]
    fn enter_in_the_map_during_play_moves_play() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, 'p', t);
        press(&mut s, 'm', t);
        assert_eq!(s.map.as_ref().unwrap().cursor, 0, "the cursor starts on the Play step");
        press(&mut s, 'j', t);
        press(&mut s, 'j', t);
        code(&mut s, KeyCode::Enter, t);
        assert!(s.map.is_none());
        assert_eq!(s.play.as_ref().map(|p| p.at), Some(2));
    }

    #[test]
    fn esc_and_m_close_the_map_and_keep_play() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, 'p', t);
        press(&mut s, 'j', t); // not in the map: scrolls
        press(&mut s, 'm', t);
        code(&mut s, KeyCode::Esc, t);
        assert!(s.map.is_none());
        assert_eq!(s.play.as_ref().map(|p| p.at), Some(0));
        press(&mut s, 'm', t);
        press(&mut s, 'm', t);
        assert!(s.map.is_none());
        assert!(s.play.is_some());
    }

    #[test]
    fn map_ignores_the_mouse_and_other_keys() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, 'm', t);
        press(&mut s, 'w', t);
        press(&mut s, 'p', t);
        press(&mut s, 'd', t);
        assert!(!s.glossary && s.play.is_none() && !s.classic(0, 0));
        s.handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 3,
                row: 3,
                modifiers: KeyModifiers::NONE,
            },
            t,
        );
        assert!(s.map.is_some());
        press(&mut s, 'q', t);
        assert!(s.quit);
    }

    #[test]
    fn map_ignores_the_wheel() {
        let theme = crate::ui::render::Theme::detect(crate::config::Icons::Plain, false);
        let wheel = |s: &mut State, t: Instant| {
            crate::ui::render::render_buffer(s, &theme, 60, 12, t); // fills the hit map
            s.handle_mouse(
                MouseEvent {
                    kind: MouseEventKind::ScrollDown,
                    column: 40,
                    row: 6,
                    modifiers: KeyModifiers::NONE,
                },
                t,
            );
        };
        let t = Instant::now();
        let mut control = state();
        wheel(&mut control, t);
        assert!(control.scroll > 0, "the wheel scrolls the diff when no map is open");
        let mut s = state();
        press(&mut s, 'm', t);
        wheel(&mut s, t);
        assert_eq!(s.scroll, 0);
    }

    #[test]
    fn p_starts_play_at_step_one() {
        let t0 = Instant::now();
        let mut s = State::new(view(), true, 300);
        s.block = 1;
        press(&mut s, 'p', t0);
        assert_eq!(s.play.as_ref().map(|p| p.at), Some(0));
        assert_eq!((s.file, s.block), (0, 0));
    }

    #[test]
    fn space_finishes_then_advances() {
        let t0 = Instant::now();
        let mut s = State::new(view(), true, 300);
        press(&mut s, 'p', t0);
        assert!(!s.step_done(t0));
        press(&mut s, ' ', t0);
        assert!(s.step_done(t0), "first space finishes typing");
        assert_eq!(s.play.as_ref().unwrap().at, 0);
        press(&mut s, ' ', t0);
        assert_eq!(s.play.as_ref().unwrap().at, 1);
        assert_eq!((s.file, s.block), (0, 1));
        // The story moves to the other file on its own.
        press(&mut s, ' ', t0);
        press(&mut s, ' ', t0);
        assert_eq!(s.play.as_ref().unwrap().at, 2);
        assert_eq!(s.file, 1);
        // The last step stays put.
        press(&mut s, ' ', t0);
        press(&mut s, ' ', t0);
        assert_eq!(s.play.as_ref().unwrap().at, 2);
    }

    #[test]
    fn b_goes_back_and_esc_stops() {
        let t0 = Instant::now();
        let mut s = State::new(view(), true, 300);
        press(&mut s, 'p', t0);
        press(&mut s, ' ', t0);
        press(&mut s, ' ', t0);
        press(&mut s, 'b', t0);
        assert_eq!(s.play.as_ref().unwrap().at, 0);
        assert!(!s.step_done(t0), "going back types the step again");
        key(&mut s, KeyCode::Esc, t0);
        assert!(s.play.is_none());
        assert!(!s.quit);
    }

    #[test]
    fn rows_before_after_and_typing() {
        let t0 = Instant::now();
        let mut s = State::new(view(), true, 300);
        assert_eq!(s.row_play(0, 0, 1, t0), None, "not playing");
        press(&mut s, 'p', t0);
        // Card delay: nothing typed yet.
        assert_eq!(s.row_play(0, 0, 1, t0), Some(RowPlay::Before));
        assert_eq!(s.row_play(0, 0, 2, t0), Some(RowPlay::Before));
        // Context rows belong to no step.
        assert_eq!(s.row_play(0, 0, 0, t0), Some(RowPlay::After));
        // Later steps wait in Before.
        assert_eq!(s.row_play(0, 1, 1, t0), Some(RowPlay::Before));
        // 27 chars over 540 ms: after 270 ms, 13 typed. Row 1 costs 4.
        let mid = t0 + CARD_DELAY + Duration::from_millis(270);
        assert_eq!(s.row_play(0, 0, 1, mid), Some(RowPlay::After));
        assert_eq!(s.row_play(0, 0, 2, mid), Some(RowPlay::Typing(9)));
        let end = t0 + Duration::from_secs(10);
        assert_eq!(s.row_play(0, 0, 2, end), Some(RowPlay::After));
        assert!(s.step_done(end));
    }

    /// A walk whose first step is in code that did not change.
    fn tour() -> State {
        let notes = crate::notes::parse(
            r#"{"id": "b0b0", "created": "2026-12-30T10:00:00Z", "title": "tour",
                "source": {"kind": "worktree"}, "why": "a tour", "blocks": [], "story": [
                {"file": "lib/a.go", "lines": [3, 4], "why": "start here"},
                {"file": "src/c.rs", "lines": [2, 2], "why": "then here"}]}"#,
        )
        .unwrap();
        let diff = "diff --git a/src/c.rs b/src/c.rs\n--- a/src/c.rs\n+++ b/src/c.rs\n@@ -1 +1,2 @@\n a\n+b\n";
        State::new(
            build_view(Some(&notes), &crate::unidiff::parse(diff)),
            true,
            300,
        )
    }

    fn answer(s: &mut State) {
        s.on_resp(Resp::File("lib/a.go".into(), Some("a\nb\nc\nd\n".into())));
    }

    #[test]
    fn a_step_outside_the_diff_shows_its_file() {
        let (mut s, t) = (tour(), Instant::now());
        s.start_play(t);
        let asked = std::mem::take(&mut s.outbox);
        assert_eq!(
            asked,
            vec![Req::File {
                path: "lib/a.go".into()
            }]
        );
        assert!(s.waiting(), "the loop must wake up for the answer");
        answer(&mut s);
        let l = s.look.as_ref().unwrap();
        assert_eq!((l.path.as_str(), l.target), ("lib/a.go", 3));
        assert!(!s.waiting());
    }

    #[test]
    fn leaving_the_walk_closes_the_file_it_opened() {
        let (mut s, t) = (tour(), Instant::now());
        s.start_play(t);
        answer(&mut s);
        assert!(s.look.is_some());
        code(&mut s, KeyCode::Esc, t);
        assert!(s.play.is_none());
        assert!(s.look.is_none());
        assert!(s.jumps.is_empty(), "esc has nothing to go back to");
    }

    #[test]
    fn a_late_answer_does_not_cover_a_step_in_the_diff() {
        let (mut s, t) = (tour(), Instant::now());
        s.start_play(t);
        assert!(s.waiting());
        press(&mut s, ' ', t);
        assert_eq!(s.play.as_ref().unwrap().at, 1);
        answer(&mut s);
        assert!(s.look.is_none());
    }

    #[test]
    fn big_files_open_in_the_file_view_without_colors() {
        let mut s = State::new(view(), true, 300);
        s.jump_to("lib/a.go", 2);
        s.on_resp(Resp::File(
            "lib/a.go".into(),
            Some("package x\nfunc add() {}\n".into()),
        ));
        assert!(
            !s.look.as_ref().unwrap().runs.is_empty(),
            "small files are colored"
        );
        s.look = None;
        // Coloring runs on the screen thread here, so a huge file stays plain.
        let big: String = (0..6000).map(|i| format!("func f{i}() {{}}\n")).collect();
        s.jump_to("lib/b.go", 1);
        s.on_resp(Resp::File("lib/b.go".into(), Some(big)));
        let l = s.look.as_ref().unwrap();
        assert!(l.runs.is_empty());
        assert_eq!(l.lines.len(), 6000);
    }

    #[test]
    fn symbols_are_requested_once_and_cached() {
        let mut s = State::new(view(), true, 300);
        assert!(!s.waiting());
        s.request_symbol("add", "a.go");
        s.request_symbol("add", "a.go");
        assert_eq!(
            s.outbox,
            vec![Req::Symbol {
                name: "add".into(),
                near: "a.go".into()
            }]
        );
        assert!(s.waiting());
        // The loop sends the request and empties the outbox.
        s.outbox.clear();
        assert!(s.waiting(), "still waiting for the answer");
        s.request_symbol("add", "a.go");
        assert!(s.outbox.is_empty(), "already asked");
        let sym = Symbol {
            name: "add".into(),
            ..Symbol::default()
        };
        s.on_resp(Resp::Symbol("add".into(), sym.clone()));
        assert_eq!(s.symbols.get("add"), Some(&sym));
        assert!(!s.waiting());
        s.request_symbol("add", "a.go");
        assert!(s.outbox.is_empty(), "cached");
    }

    #[test]
    fn start_play_is_the_same_as_pressing_p() {
        let t0 = Instant::now();
        let mut s = State::new(view(), true, 300);
        s.start_play(t0);
        assert_eq!(s.play.as_ref().map(|p| p.at), Some(0));
        assert_eq!((s.file, s.block), (0, 0));
    }

    #[test]
    fn p_with_empty_diff_does_nothing() {
        let mut s = State::new(build_view(None, &[]), true, 300);
        press(&mut s, 'p', Instant::now());
        assert!(s.play.is_none());
    }

    #[test]
    fn j_scrolls_during_play() {
        let t0 = Instant::now();
        let mut s = State::new(view(), true, 300);
        s.max_scroll.set(10);
        press(&mut s, 'p', t0);
        let before = s.scroll;
        press(&mut s, 'j', t0);
        assert!(s.play.is_some());
        assert_eq!(s.scroll, before + 1);
    }

    #[test]
    fn colors_land_on_their_file() {
        let mut s = State::new(view(), true, 300);
        s.set_colors(1, crate::ui::colors::FileColors::default());
        assert!(s.view.files[1].colors.is_some());
        assert!(s.view.files[0].colors.is_none());
        s.set_colors(99, crate::ui::colors::FileColors::default());
    }

    #[test]
    fn scroll_stops_at_max_scroll() {
        let (mut s, t) = (state(), Instant::now());
        s.max_scroll.set(1);
        for _ in 0..5 {
            press(&mut s, 'j', t);
        }
        assert_eq!(s.scroll, 1);
    }

    #[test]
    fn tab_switches_focus_and_j_moves_files_in_the_list() {
        let (mut s, t) = (state(), Instant::now());
        assert_eq!(s.focus, Focus::Diff);
        code(&mut s, KeyCode::Tab, t);
        assert_eq!(s.focus, Focus::Files);
        press(&mut s, 'j', t);
        assert_eq!(s.file, 1);
        press(&mut s, 'j', t);
        assert_eq!(s.file, 1);
        press(&mut s, 'k', t);
        assert_eq!(s.file, 0);
        code(&mut s, KeyCode::Tab, t);
        assert_eq!(s.focus, Focus::Diff);
    }

    #[test]
    fn file_and_block_motion() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, ']', t);
        press(&mut s, 'b', t);
        assert_eq!((s.file, s.block), (0, 1));
        press(&mut s, ']', t);
        press(&mut s, 'b', t);
        assert_eq!((s.file, s.block), (0, 1));
        press(&mut s, '[', t);
        press(&mut s, 'b', t);
        assert_eq!(s.block, 0);
        press(&mut s, ']', t);
        press(&mut s, 'f', t);
        assert_eq!((s.file, s.block), (1, 0));
        press(&mut s, '[', t);
        press(&mut s, 'f', t);
        assert_eq!(s.file, 0);
        press(&mut s, ']', t);
        press(&mut s, 'x', t);
        press(&mut s, 'j', t);
        assert_eq!(s.scroll, 1);
    }

    #[test]
    fn space_flips_and_starts_animation() {
        let (mut s, t0) = (state(), Instant::now());
        assert_eq!(s.side(0, 0), Side::After);
        assert_eq!(s.flip_progress(t0), None);
        press(&mut s, ' ', t0);
        assert_eq!(s.side(0, 0), Side::Before);
        assert_eq!(s.side(0, 1), Side::After);
        assert_eq!(s.flip_progress(t0), Some(0.0));
        let mid = s.flip_progress(t0 + Duration::from_millis(150)).unwrap();
        assert!((mid - 0.5).abs() < 0.01, "{mid}");
        assert!(s.animating(t0 + Duration::from_millis(10)));
        assert_eq!(s.flip_progress(t0 + Duration::from_millis(300)), None);
        press(&mut s, ' ', t0);
        assert_eq!(s.side(0, 0), Side::After);
    }

    #[test]
    fn animation_off_flips_instantly() {
        let (mut s, t0) = (State::new(view(), false, 300), Instant::now());
        press(&mut s, ' ', t0);
        assert_eq!(s.side(0, 0), Side::Before);
        assert_eq!(s.flip_progress(t0), None);
        assert!(!s.animating(t0));
    }

    #[test]
    fn d_toggles_classic_for_current_block_only() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, 'd', t);
        assert!(s.classic(0, 0));
        assert!(!s.classic(0, 1));
        press(&mut s, 'd', t);
        assert!(!s.classic(0, 0));
    }

    #[test]
    fn w_toggles_glossary_esc_closes_it_and_q_quits() {
        let (mut s, t) = (state(), Instant::now());
        press(&mut s, 'w', t);
        assert!(s.glossary);
        code(&mut s, KeyCode::Esc, t);
        assert!(!s.glossary);
        assert!(!s.quit);
        press(&mut s, 'q', t);
        assert!(s.quit);
    }

    #[test]
    fn enter_and_digits_jump_to_see_target_and_esc_goes_back() {
        let (mut s, t) = (state(), Instant::now());
        assert_eq!(s.jump_targets(), [(1, 0)]);
        code(&mut s, KeyCode::Enter, t);
        assert_eq!((s.file, s.block), (1, 0));
        code(&mut s, KeyCode::Esc, t);
        assert_eq!((s.file, s.block), (0, 0));
        press(&mut s, '1', t);
        assert_eq!((s.file, s.block), (1, 0));
        code(&mut s, KeyCode::Esc, t);
        press(&mut s, '2', t);
        assert_eq!((s.file, s.block), (0, 0));
    }

    #[test]
    fn empty_view_does_not_panic() {
        let mut s = State::new(build_view(None, &[]), true, 300);
        let t = Instant::now();
        let keys = "jk []fb dw12qx".chars().collect::<Vec<_>>();
        for c in keys {
            press(&mut s, c, t);
        }
        for k in [
            KeyCode::Tab,
            KeyCode::Enter,
            KeyCode::Esc,
            KeyCode::Up,
            KeyCode::Down,
        ] {
            code(&mut s, k, t);
        }
        assert!(s.jump_targets().is_empty());
        let _: &View = &s.view;
    }
}
