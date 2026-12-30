//! Parse unified diff text (from `git diff`) into files, blocks and lines.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Added,
    Deleted,
    Modified,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub status: FileStatus,
    pub binary: bool,
    pub blocks: Vec<Block>,
}

impl FileDiff {
    /// The path to show: the new one, or the old one for deleted files.
    pub fn path(&self) -> &str {
        self.new_path
            .as_deref()
            .or(self.old_path.as_deref())
            .unwrap_or("")
    }

    /// (added, removed) line counts.
    pub fn counts(&self) -> (usize, usize) {
        let mut a = 0;
        let mut r = 0;
        for l in self.blocks.iter().flat_map(|b| &b.lines) {
            match l.kind {
                LineKind::Added => a += 1,
                LineKind::Removed => r += 1,
                LineKind::Context => {}
            }
        }
        (a, r)
    }
}

/// Read one C-style quoted string (git quotes odd file names this way).
/// Returns the text and what follows the closing quote.
fn unquote(s: &str) -> Option<(String, &str)> {
    let body = s.strip_prefix('"')?;
    let bytes = body.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((String::from_utf8_lossy(&out).into_owned(), &body[i + 1..])),
            b'\\' => {
                i += 1;
                let c = *bytes.get(i)?;
                match c {
                    b'0'..=b'7' => {
                        let mut v = 0u32;
                        let mut n = 0;
                        while n < 3 && i < bytes.len() && (b'0'..=b'7').contains(&bytes[i]) {
                            v = v * 8 + u32::from(bytes[i] - b'0');
                            i += 1;
                            n += 1;
                        }
                        out.push(v as u8);
                        continue;
                    }
                    b't' => out.push(b'\t'),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    other => out.push(other),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    None
}

/// A path as git prints it: plain, or quoted.
fn path_text(s: &str) -> String {
    match unquote(s) {
        Some((p, _)) => p,
        None => s.to_string(),
    }
}

/// `a/x`-style path from a `---`/`+++` line. `/dev/null` is `None`.
fn header_path(rest: &str, prefix: &str) -> Option<String> {
    let rest = rest.trim_end_matches('\t');
    if rest == "/dev/null" {
        return None;
    }
    let p = path_text(rest);
    Some(p.strip_prefix(prefix).map_or(p.clone(), str::to_string))
}

/// Best guess of the path from `diff --git a/P b/P` (same path twice).
fn git_line_path(rest: &str) -> Option<String> {
    if rest.starts_with('"') {
        let (a, after) = unquote(rest)?;
        let (b, _) = unquote(after.trim_start())?;
        let (a, b) = (a.strip_prefix("a/")?, b.strip_prefix("b/")?);
        return (a == b).then(|| a.to_string());
    }
    let n = rest.len();
    if n.is_multiple_of(2) {
        return None;
    }
    let mid = (n - 1) / 2;
    if !rest.is_char_boundary(mid) || !rest.is_char_boundary(mid + 1) {
        return None;
    }
    let (l, r) = (&rest[..mid], &rest[mid + 1..]);
    let (l, r) = (l.strip_prefix("a/")?, r.strip_prefix("b/")?);
    (l == r).then(|| l.to_string())
}

fn parse_range(s: &str) -> Option<u32> {
    s.trim_start_matches(['-', '+'])
        .split(',')
        .next()?
        .parse()
        .ok()
}

pub fn parse(diff: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let (mut old_no, mut new_no) = (0u32, 0u32);
    let mut in_block = false;

    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let p = git_line_path(rest);
            files.push(FileDiff {
                old_path: p.clone(),
                new_path: p,
                status: FileStatus::Modified,
                binary: false,
                blocks: Vec::new(),
            });
            in_block = false;
            continue;
        }
        let Some(f) = files.last_mut() else { continue };

        if line.starts_with("@@ ") {
            let mut parts = line.split_whitespace().skip(1);
            let o = parts.next().and_then(parse_range);
            let n = parts.next().and_then(parse_range);
            if let (Some(o), Some(n)) = (o, n) {
                old_no = o;
                new_no = n;
                f.blocks.push(Block {
                    old_start: o,
                    new_start: n,
                    lines: Vec::new(),
                });
                in_block = true;
            }
            continue;
        }

        if in_block {
            let (kind, text) = match line.as_bytes().first() {
                Some(b'+') => (LineKind::Added, &line[1..]),
                Some(b'-') => (LineKind::Removed, &line[1..]),
                Some(b' ') => (LineKind::Context, &line[1..]),
                None => (LineKind::Context, ""),
                Some(b'\\') => continue,
                Some(_) => {
                    in_block = false;
                    continue;
                }
            };
            let (o, n) = match kind {
                LineKind::Context => (Some(old_no), Some(new_no)),
                LineKind::Removed => (Some(old_no), None),
                LineKind::Added => (None, Some(new_no)),
            };
            old_no += u32::from(o.is_some());
            new_no += u32::from(n.is_some());
            if let Some(b) = f.blocks.last_mut() {
                b.lines.push(DiffLine {
                    kind,
                    old_no: o,
                    new_no: n,
                    text: text.to_string(),
                });
            }
            continue;
        }

        if let Some(r) = line.strip_prefix("--- ") {
            f.old_path = header_path(r, "a/");
        } else if let Some(r) = line.strip_prefix("+++ ") {
            f.new_path = header_path(r, "b/");
        } else if line.starts_with("new file mode") {
            f.status = FileStatus::Added;
        } else if line.starts_with("deleted file mode") {
            f.status = FileStatus::Deleted;
        } else if let Some(r) = line.strip_prefix("rename from ") {
            f.status = FileStatus::Renamed;
            f.old_path = Some(path_text(r));
        } else if let Some(r) = line.strip_prefix("rename to ") {
            f.status = FileStatus::Renamed;
            f.new_path = Some(path_text(r));
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            f.binary = true;
        }
    }
    for f in &mut files {
        if f.status == FileStatus::Deleted {
            f.new_path = None;
        } else if f.status == FileStatus::Added {
            f.old_path = None;
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SAMPLE: &str = "\
diff --git a/src/buf.c b/src/buf.c
index 1111111..2222222 100644
--- a/src/buf.c
+++ b/src/buf.c
@@ -38,3 +38,4 @@
 size_t cap = buf->cap;
-int max = 10;
+int max = 20;
+if (n > cap) return -1;
 memcpy(dst, src, n);
";

    #[test]
    fn parses_modified_file_blocks() {
        let files = parse(SAMPLE);
        assert_eq!(files.len(), 1);
        let f = &files[0];
        assert_eq!(f.path(), "src/buf.c");
        assert_eq!(f.status, FileStatus::Modified);
        assert_eq!(f.blocks.len(), 1);
        let kinds: Vec<LineKind> = f.blocks[0].lines.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            [
                LineKind::Context,
                LineKind::Removed,
                LineKind::Added,
                LineKind::Added,
                LineKind::Context
            ]
        );
        let l = &f.blocks[0].lines;
        assert_eq!(l[2].new_no, Some(39));
        assert_eq!(l[4].old_no, Some(40));
        assert_eq!(l[4].new_no, Some(41));
        assert_eq!(f.counts(), (2, 1));
    }

    #[test]
    fn binary_file_has_no_blocks() {
        let d = "diff --git a/x.png b/x.png\nindex 1..2 100644\nBinary files a/x.png and b/x.png differ\n";
        let files = parse(d);
        assert_eq!(files.len(), 1);
        assert!(files[0].binary);
        assert!(files[0].blocks.is_empty());
        assert_eq!(files[0].path(), "x.png");
    }

    #[test]
    fn rename_and_delete_status() {
        let d = "diff --git a/a.c b/b.c\nsimilarity index 100%\nrename from a.c\nrename to b.c\n\
diff --git a/old.c b/old.c\ndeleted file mode 100644\nindex 1..0\n--- a/old.c\n+++ /dev/null\n@@ -1 +0,0 @@\n-gone\n";
        let files = parse(d);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].status, FileStatus::Renamed);
        assert_eq!(files[0].old_path.as_deref(), Some("a.c"));
        assert_eq!(files[0].new_path.as_deref(), Some("b.c"));
        assert_eq!(files[1].status, FileStatus::Deleted);
        assert_eq!(files[1].new_path, None);
        assert_eq!(files[1].path(), "old.c");
    }

    #[test]
    fn no_newline_marker_is_ignored() {
        let d = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n\\ No newline at end of file\n+b\n\\ No newline at end of file\n";
        let files = parse(d);
        assert_eq!(files[0].blocks[0].lines.len(), 2);
    }

    #[test]
    fn spaced_and_non_ascii_paths() {
        let d = "diff --git a/dir name/héllo.c b/dir name/héllo.c\n--- a/dir name/héllo.c\t\n+++ b/dir name/héllo.c\t\n@@ -1 +1 @@\n-a\n+b\n";
        let files = parse(d);
        assert_eq!(files[0].path(), "dir name/héllo.c");
    }

    #[test]
    fn dashes_inside_a_block_are_lines_not_headers() {
        let d = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n--- not a header\n+++ also not\n";
        let files = parse(d);
        assert_eq!(files[0].blocks[0].lines.len(), 2);
        assert_eq!(files[0].path(), "f");
    }

    #[test]
    fn git_quoted_paths_are_unquoted() {
        let d = "diff --git \"a/qu\\\"ote.txt\" \"b/qu\\\"ote.txt\"\n--- \"a/qu\\\"ote.txt\"\n+++ \"b/qu\\\"ote.txt\"\n@@ -1 +1 @@\n-a\n+b\n\
diff --git \"a/t\\tab.bin\" \"b/t\\tab.bin\"\nBinary files \"a/t\\tab.bin\" and \"b/t\\tab.bin\" differ\n";
        let files = parse(d);
        assert_eq!(files[0].path(), "qu\"ote.txt");
        assert_eq!(files[1].path(), "t\tab.bin");
        assert!(files[1].binary);
    }
}
