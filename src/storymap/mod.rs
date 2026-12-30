//! The story map: the steps of the story as a tree, or as boxes joined by lines.
//! Pure: text lines and colour spans in, no drawing here.

pub mod graph;
pub mod layout;
pub mod text;
pub mod tree;

/// What the map needs to know about one step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepInfo {
    pub path: String,
    pub lines: (u32, u32),
    /// What the step does (or why we go there).
    pub text: String,
}

/// Step `from` affects step `to` (0-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub why: String,
}

/// Where a step is in Play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Later,
    Now,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanKind {
    Now,
    Done,
    Link,
    LinkNow,
}

/// A coloured stretch of one line, in display columns (`end` is not included).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub row: usize,
    pub start: usize,
    pub end: usize,
    pub kind: SpanKind,
}

/// The cells of one line that belong to a step (for the cursor). Boxes side by side share
/// rows, so each box has its own region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub row: usize,
    pub start: usize,
    pub end: usize,
    pub step: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Map {
    pub lines: Vec<String>,
    pub spans: Vec<Span>,
    /// The step each line belongs to (`None` for lines that belong to none).
    pub row_step: Vec<Option<usize>>,
    pub regions: Vec<Region>,
}

/// The mark glyph of a step.
pub fn mark_glyph(m: Mark) -> &'static str {
    match m {
        Mark::Later => "○",
        Mark::Now => "▶",
        Mark::Done => "✓",
    }
}

/// "line 3" or "lines 3 to 9".
pub fn lines_label(lines: (u32, u32)) -> String {
    if lines.0 == lines.1 {
        format!("line {}", lines.0)
    } else {
        format!("lines {} to {}", lines.0, lines.1)
    }
}

/// The tree, always.
pub fn tree(steps: &[StepInfo], links: &[Link], marks: &[Mark], width: usize) -> Map {
    tree::tree(steps, links, marks, width)
}

/// The boxed graph, when it fits `width` columns and `height` rows.
pub fn graph(
    steps: &[StepInfo],
    links: &[Link],
    marks: &[Mark],
    width: usize,
    height: usize,
) -> Option<Map> {
    graph::graph(steps, links, marks, width, height)
}

/// The graph when it fits, else the tree.
pub fn render(
    steps: &[StepInfo],
    links: &[Link],
    marks: &[Mark],
    width: usize,
    height: usize,
) -> Map {
    graph(steps, links, marks, width, height).unwrap_or_else(|| tree(steps, links, marks, width))
}
