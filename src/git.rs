//! Run git and pick which changes to show.

use crate::proc::{self, ProcError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const TIMEOUT: Duration = Duration::from_secs(30);

/// Which changes a notes file is about.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    Worktree,
    Staged,
    Commit { rev: String },
    Range { from: String, to: String },
}

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("not a git repository")]
    NotARepo,
    #[error("git was not found on PATH")]
    NotFound,
    #[error("git failed: {0}")]
    Git(String),
    #[error("not a safe git revision: {0}")]
    BadRev(String),
}

/// Untracked files bigger than this are shown as binary, not read.
const MAX_UNTRACKED: u64 = 2_000_000;

/// Write a path the way git does: quoted only when it has to be.
fn quote_path(p: &str) -> String {
    if !p.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
        return p.to_string();
    }
    let mut out = String::from("\"");
    for c in p.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\{:03o}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A unified diff that adds the whole file.
fn added_file_diff(name: &str, bytes: &[u8], too_big: bool) -> String {
    let a = quote_path(&format!("a/{name}"));
    let b = quote_path(&format!("b/{name}"));
    let mut d = format!("diff --git {a} {b}\nnew file mode 100644\n");
    if too_big || bytes[..bytes.len().min(8000)].contains(&0) {
        d.push_str(&format!("Binary files /dev/null and {b} differ\n"));
        return d;
    }
    if bytes.is_empty() {
        return d;
    }
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    d.push_str(&format!(
        "--- /dev/null\n+++ {b}\n@@ -0,0 +1,{} @@\n",
        lines.len()
    ));
    for l in &lines {
        d.push('+');
        d.push_str(l.strip_suffix('\n').unwrap_or(l));
        d.push('\n');
    }
    if !text.ends_with('\n') {
        d.push_str("\\ No newline at end of file\n");
    }
    d
}

#[derive(Debug, Clone)]
pub struct Repo {
    pub root: PathBuf,
}

/// A short label for where we are: the repo folder's name, plus the
/// folder inside the repo when `cwd` is below the root.
/// `revai` at the root, `revai/src/ui` in a sub folder.
pub fn place_label(root: &Path, cwd: &Path) -> String {
    let name = root.file_name().map_or_else(
        || root.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    match cwd.strip_prefix(root) {
        Ok(rel) if !rel.as_os_str().is_empty() => {
            let rel: Vec<_> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect();
            format!("{name}/{}", rel.join("/"))
        }
        _ => name,
    }
}

/// A revision name that is safe to pass to git.
pub fn valid_rev(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && !s.starts_with('-')
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._/-@^~".contains(c))
}

fn map_proc(e: ProcError) -> GitError {
    match e {
        ProcError::NotFound(_) => GitError::NotFound,
        ProcError::Timeout(_) => GitError::Git("timed out".into()),
        ProcError::Io(m) => GitError::Git(m),
    }
}

impl Repo {
    pub fn discover(start: &Path) -> Result<Repo, GitError> {
        let mut c = Command::new("git");
        c.args(["rev-parse", "--show-toplevel"]).current_dir(start);
        let out = proc::run(c, TIMEOUT).map_err(map_proc)?;
        if !out.ok {
            return Err(GitError::NotARepo);
        }
        let root = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(Repo {
            root: PathBuf::from(root),
        })
    }

    fn git(&self, args: &[&str]) -> Result<proc::Output, GitError> {
        let mut c = Command::new("git");
        c.args(["-c", "core.quotepath=off"])
            .args(args)
            .current_dir(&self.root);
        proc::run(c, TIMEOUT).map_err(map_proc)
    }

    fn resolves(&self, rev: &str) -> bool {
        self.git(&["rev-parse", "--verify", "-q", rev])
            .map(|o| o.ok)
            .unwrap_or(false)
    }

    /// `git diff` with safe options. Revs are checked before git runs.
    fn tracked_diff(&self, extra: &[&str]) -> Result<String, GitError> {
        let mut args = vec![
            "diff",
            "--diff-algorithm=histogram",
            "--no-ext-diff",
            "--no-color",
            "--no-textconv",
        ];
        args.extend_from_slice(extra);
        args.push("--");
        let out = self.git(&args)?;
        if !out.ok {
            return Err(GitError::Git(out.stderr));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// New files git does not track yet, as "added file" diffs. We write
    /// these ourselves so a thousand new files cost one git call, not a
    /// thousand, and odd entries (a nested repo) cannot break the diff.
    fn untracked_diff(&self) -> Result<String, GitError> {
        let out = self.git(&["ls-files", "--others", "--exclude-standard", "-z"])?;
        if !out.ok {
            return Err(GitError::Git(out.stderr));
        }
        let mut text = String::new();
        for name in out.stdout.split(|b| *b == 0).filter(|n| !n.is_empty()) {
            let name = String::from_utf8_lossy(name).into_owned();
            if name.ends_with('/') || name == ".revai" || name.starts_with(".revai/") {
                continue;
            }
            let path = self.root.join(&name);
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let (bytes, too_big) = if meta.file_type().is_symlink() {
                match std::fs::read_link(&path) {
                    Ok(t) => (t.to_string_lossy().into_owned().into_bytes(), false),
                    Err(_) => continue,
                }
            } else if meta.is_file() && meta.len() <= MAX_UNTRACKED {
                match std::fs::read(&path) {
                    Ok(b) => (b, false),
                    Err(_) => continue,
                }
            } else if meta.is_file() {
                (Vec::new(), true)
            } else {
                continue;
            };
            text.push_str(&added_file_diff(&name, &bytes, too_big));
        }
        Ok(text)
    }

    /// Paths with a whole-word match of `name` on the "after" side of `src`
    /// (the disk with untracked files, the index, a commit, or a range's
    /// end). Empty on any error or for a name that is not a plain word.
    pub fn grep_files(&self, src: &Source, name: &str) -> Vec<String> {
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Vec::new();
        }
        let mut args = vec!["grep", "-l", "-z", "-w", "-F", "-I"];
        let rev = match src {
            Source::Worktree => {
                args.extend(["--untracked", "--exclude-standard"]);
                None
            }
            Source::Staged => {
                args.push("--cached");
                None
            }
            Source::Commit { rev } if valid_rev(rev) => Some(rev.as_str()),
            Source::Range { from, to } if valid_rev(from) && valid_rev(to) => Some(to.as_str()),
            _ => return Vec::new(),
        };
        args.extend(["-e", name]);
        if let Some(r) = rev {
            args.push(r);
        }
        args.push("--");
        let Ok(out) = self.git(&args) else {
            return Vec::new();
        };
        if !out.ok {
            // Exit 1 just means no match.
            return Vec::new();
        }
        let prefix = rev.map(|r| format!("{r}:"));
        out.stdout
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .filter_map(|p| {
                let p = String::from_utf8(p.to_vec()).ok()?;
                match &prefix {
                    Some(pre) => p.strip_prefix(pre.as_str()).map(str::to_string),
                    None => Some(p),
                }
            })
            .collect()
    }

    /// A blob's text, like `HEAD:src/a.rs`. `None` if git cannot give it
    /// or it is not UTF-8.
    fn blob(&self, spec: &str) -> Option<String> {
        let out = self.git(&["cat-file", "blob", spec]).ok()?;
        if !out.ok {
            return None;
        }
        String::from_utf8(out.stdout).ok()
    }

    /// The whole old and new text of one changed file, for syntax colors.
    /// A side that does not exist or cannot be read is `None`.
    pub fn sides(
        &self,
        src: &Source,
        old_path: Option<&str>,
        new_path: Option<&str>,
    ) -> (Option<String>, Option<String>) {
        fn safe(p: Option<&str>) -> Option<&str> {
            p.filter(|p| {
                !p.is_empty() && !p.starts_with('/') && !p.split('/').any(|part| part == "..")
            })
        }
        let (old_path, new_path) = (safe(old_path), safe(new_path));
        let at = |rev: &str, p: Option<&str>| p.and_then(|p| self.blob(&format!("{rev}:{p}")));
        match src {
            Source::Worktree => {
                let new = new_path.and_then(|p| {
                    let path = self.root.join(p);
                    let meta = std::fs::symlink_metadata(&path).ok()?;
                    if !meta.is_file() {
                        return None;
                    }
                    String::from_utf8(std::fs::read(path).ok()?).ok()
                });
                (at("HEAD", old_path), new)
            }
            Source::Staged => (at("HEAD", old_path), at("", new_path)),
            Source::Commit { rev } if valid_rev(rev) => {
                (at(&format!("{rev}^"), old_path), at(rev, new_path))
            }
            Source::Range { from, to } if valid_rev(from) && valid_rev(to) => {
                (at(from, old_path), at(to, new_path))
            }
            _ => (None, None),
        }
    }

    pub fn diff(&self, src: &Source) -> Result<String, GitError> {
        match src {
            Source::Worktree => {
                let base = if self.resolves("HEAD") {
                    "HEAD"
                } else {
                    EMPTY_TREE
                };
                let mut text = self.tracked_diff(&[base])?;
                text.push_str(&self.untracked_diff()?);
                Ok(text)
            }
            Source::Staged => {
                let base = if self.resolves("HEAD") {
                    "HEAD"
                } else {
                    EMPTY_TREE
                };
                self.tracked_diff(&["--cached", base])
            }
            Source::Commit { rev } => {
                if !valid_rev(rev) {
                    return Err(GitError::BadRev(rev.clone()));
                }
                let parent = format!("{rev}^");
                let base = if self.resolves(&parent) {
                    parent.as_str()
                } else {
                    EMPTY_TREE
                };
                self.tracked_diff(&[base, rev])
            }
            Source::Range { from, to } => {
                for r in [from, to] {
                    if !valid_rev(r) {
                        return Err(GitError::BadRev(r.clone()));
                    }
                }
                self.tracked_diff(&[from, to])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unidiff::{FileStatus, parse};
    use std::path::Path;
    use std::process::Command;

    fn sh(dir: &Path, args: &[&str]) {
        let st = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap();
        assert!(st.success(), "git {args:?} failed");
    }

    fn repo() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        sh(d.path(), &["init", "-q", "-b", "main"]);
        d
    }

    fn write(d: &Path, name: &str, text: &str) {
        std::fs::write(d.join(name), text).unwrap();
    }

    #[test]
    fn sides_for_worktree_staged_commit_range() {
        let d = repo();
        let p = d.path();
        write(p, "a.rs", "one\n");
        sh(p, &["add", "."]);
        sh(p, &["commit", "-qm", "c1"]);
        write(p, "a.rs", "two\n");
        sh(p, &["add", "."]);
        sh(p, &["commit", "-qm", "c2"]);
        write(p, "a.rs", "three\n");
        sh(p, &["add", "."]);
        write(p, "a.rs", "four\n");
        let r = Repo::discover(p).unwrap();
        let s = |src: Source| r.sides(&src, Some("a.rs"), Some("a.rs"));
        let pair = |o: &str, n: &str| (Some(o.to_string()), Some(n.to_string()));
        assert_eq!(s(Source::Worktree), pair("two\n", "four\n"));
        assert_eq!(s(Source::Staged), pair("two\n", "three\n"));
        assert_eq!(
            s(Source::Commit { rev: "HEAD".into() }),
            pair("one\n", "two\n")
        );
        assert_eq!(
            s(Source::Range {
                from: "HEAD~1".into(),
                to: "HEAD".into()
            }),
            pair("one\n", "two\n")
        );
        assert_eq!(
            r.sides(&Source::Worktree, Some("../x"), Some("/etc/passwd")),
            (None, None)
        );
    }

    #[test]
    fn sides_missing_are_none() {
        let d = repo();
        let p = d.path();
        write(p, "new.rs", "fresh\n");
        let r = Repo::discover(p).unwrap();
        assert_eq!(
            r.sides(&Source::Worktree, None, Some("new.rs")),
            (None, Some("fresh\n".into()))
        );
        write(p, "gone.rs", "x\n");
        sh(p, &["add", "."]);
        sh(p, &["commit", "-qm", "c"]);
        std::fs::remove_file(p.join("gone.rs")).unwrap();
        assert_eq!(
            r.sides(&Source::Worktree, Some("gone.rs"), None),
            (Some("x\n".into()), None)
        );
    }

    #[test]
    fn grep_files_for_each_source() {
        let d = repo();
        let p = d.path();
        write(p, "a.go", "package x\nfunc add() {}\n");
        sh(p, &["add", "."]);
        sh(p, &["commit", "-qm", "c1"]);
        write(p, "b.go", "package x\nfunc g() { add() }\n");
        write(p, "c.go", "package x\nfunc addx() {}\n");
        let r = Repo::discover(p).unwrap();
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        // Worktree: tracked and untracked, whole words only (not addx).
        assert_eq!(
            sorted(r.grep_files(&Source::Worktree, "add")),
            ["a.go", "b.go"]
        );
        // Staged: the index.
        assert_eq!(sorted(r.grep_files(&Source::Staged, "add")), ["a.go"]);
        sh(p, &["add", "b.go"]);
        assert_eq!(
            sorted(r.grep_files(&Source::Staged, "add")),
            ["a.go", "b.go"]
        );
        // A commit and a range: the committed files, without the `rev:` prefix.
        let head = Source::Commit { rev: "HEAD".into() };
        assert_eq!(r.grep_files(&head, "add"), ["a.go"]);
        let range = Source::Range {
            from: "HEAD".into(),
            to: "HEAD".into(),
        };
        assert_eq!(r.grep_files(&range, "add"), ["a.go"]);
        // Nothing found, and names that are not plain words, give nothing.
        assert!(r.grep_files(&Source::Worktree, "nothing_here").is_empty());
        assert!(r.grep_files(&Source::Worktree, "-e x").is_empty());
        assert!(r.grep_files(&Source::Worktree, "").is_empty());
        let bad = Source::Commit {
            rev: "--output=x".into(),
        };
        assert!(r.grep_files(&bad, "add").is_empty());
    }

    #[test]
    fn place_label_for_root_and_sub_folders() {
        let root = Path::new("/home/me/work/revai");
        assert_eq!(place_label(root, root), "revai");
        assert_eq!(place_label(root, &root.join("src/ui")), "revai/src/ui");
        assert_eq!(place_label(root, Path::new("/elsewhere")), "revai");
        assert_eq!(place_label(Path::new("/"), Path::new("/")), "/");
    }

    #[test]
    fn valid_rev_rules() {
        for ok in ["main", "HEAD~1", "feature/x-1", "abc123"] {
            assert!(valid_rev(ok), "{ok}");
        }
        for bad in ["", "-p", "a..b", "a b", "--output=x"] {
            assert!(!valid_rev(bad), "{bad}");
        }
    }

    #[test]
    fn worktree_diff_includes_untracked_files() {
        let d = repo();
        write(d.path(), "a.txt", "1\n");
        sh(d.path(), &["add", "."]);
        sh(d.path(), &["commit", "-qm", "one"]);
        write(d.path(), "a.txt", "2\n");
        write(d.path(), "new.txt", "hello\n");
        let r = Repo::discover(d.path()).unwrap();
        let files = parse(&r.diff(&Source::Worktree).unwrap());
        let paths: Vec<&str> = files.iter().map(|f| f.path()).collect();
        assert!(paths.contains(&"a.txt"), "{paths:?}");
        assert!(paths.contains(&"new.txt"), "{paths:?}");
        let new = files.iter().find(|f| f.path() == "new.txt").unwrap();
        assert_eq!(new.status, FileStatus::Added);
    }

    #[test]
    fn worktree_diff_in_repo_without_commits() {
        let d = repo();
        write(d.path(), "only.txt", "x\n");
        let r = Repo::discover(d.path()).unwrap();
        let files = parse(&r.diff(&Source::Worktree).unwrap());
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path(), "only.txt");
    }

    #[test]
    fn staged_commit_and_range_sources() {
        let d = repo();
        write(d.path(), "a.txt", "1\n");
        sh(d.path(), &["add", "."]);
        sh(d.path(), &["commit", "-qm", "one"]);
        write(d.path(), "a.txt", "2\n");
        sh(d.path(), &["commit", "-qam", "two"]);
        write(d.path(), "a.txt", "3\n");
        sh(d.path(), &["add", "a.txt"]);
        write(d.path(), "a.txt", "4\n");
        let r = Repo::discover(d.path()).unwrap();
        let staged = r.diff(&Source::Staged).unwrap();
        assert!(staged.contains("+3") && !staged.contains("+4"), "{staged}");
        let last = r.diff(&Source::Commit { rev: "HEAD".into() }).unwrap();
        assert!(last.contains("+2"), "{last}");
        let range = r
            .diff(&Source::Range {
                from: "HEAD~1".into(),
                to: "HEAD".into(),
            })
            .unwrap();
        assert_eq!(parse(&range)[0].counts(), parse(&last)[0].counts());
    }

    #[test]
    fn external_diff_is_never_run() {
        let d = repo();
        write(d.path(), "a.txt", "1\n");
        sh(d.path(), &["add", "."]);
        sh(d.path(), &["commit", "-qm", "one"]);
        sh(d.path(), &["config", "diff.external", "false"]);
        write(d.path(), "a.txt", "2\n");
        let r = Repo::discover(d.path()).unwrap();
        let diff = r.diff(&Source::Worktree).unwrap();
        assert!(diff.contains("+2"), "{diff}");
    }

    #[test]
    fn bad_rev_is_refused() {
        let d = repo();
        let r = Repo::discover(d.path()).unwrap();
        let e = r.diff(&Source::Commit { rev: "-p".into() }).unwrap_err();
        assert!(matches!(e, GitError::BadRev(_)), "{e:?}");
    }

    #[test]
    fn not_a_repo_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let e = Repo::discover(d.path()).unwrap_err();
        assert!(matches!(e, GitError::NotARepo), "{e:?}");
    }

    #[test]
    fn nested_repo_does_not_break_the_diff() {
        let d = repo();
        write(d.path(), "a.txt", "1\n");
        sh(d.path(), &["add", "."]);
        sh(d.path(), &["commit", "-qm", "one"]);
        std::fs::create_dir(d.path().join("nested")).unwrap();
        sh(&d.path().join("nested"), &["init", "-q"]);
        write(&d.path().join("nested"), "x.txt", "x\n");
        write(d.path(), "ok.txt", "fine\n");
        let r = Repo::discover(d.path()).unwrap();
        let files = parse(&r.diff(&Source::Worktree).unwrap());
        assert!(files.iter().any(|f| f.path() == "ok.txt"), "{files:?}");
    }

    #[test]
    fn autocrlf_warning_does_not_break_the_diff() {
        let d = repo();
        write(d.path(), "a.txt", "1\n");
        sh(d.path(), &["add", "."]);
        sh(d.path(), &["commit", "-qm", "one"]);
        sh(d.path(), &["config", "core.autocrlf", "true"]);
        write(d.path(), "new.txt", "line\n");
        let r = Repo::discover(d.path()).unwrap();
        let files = parse(&r.diff(&Source::Worktree).unwrap());
        assert!(files.iter().any(|f| f.path() == "new.txt"), "{files:?}");
    }

    #[test]
    fn revai_folder_is_never_listed() {
        let d = repo();
        write(d.path(), "a.txt", "1\n");
        sh(d.path(), &["add", "."]);
        sh(d.path(), &["commit", "-qm", "one"]);
        std::fs::create_dir_all(d.path().join(".revai/notes")).unwrap();
        write(&d.path().join(".revai/notes"), "x.json", "{}");
        write(d.path(), "real.txt", "r\n");
        let r = Repo::discover(d.path()).unwrap();
        let files = parse(&r.diff(&Source::Worktree).unwrap());
        let paths: Vec<&str> = files.iter().map(|f| f.path()).collect();
        assert_eq!(paths, ["real.txt"]);
    }

    #[test]
    fn untracked_binary_empty_and_no_newline_files() {
        let d = repo();
        write(d.path(), "a.txt", "1\n");
        sh(d.path(), &["add", "."]);
        sh(d.path(), &["commit", "-qm", "one"]);
        std::fs::write(d.path().join("bin.dat"), [0u8, 1, 2, 0, 255]).unwrap();
        write(d.path(), "empty.txt", "");
        write(d.path(), "nonl.txt", "abc");
        write(d.path(), "q\"uote.txt", "x\ny\n");
        let r = Repo::discover(d.path()).unwrap();
        let files = parse(&r.diff(&Source::Worktree).unwrap());
        let get = |p: &str| {
            files
                .iter()
                .find(|f| f.path() == p)
                .unwrap_or_else(|| panic!("{p} missing in {files:?}"))
        };
        assert!(get("bin.dat").binary);
        assert_eq!(get("empty.txt").status, FileStatus::Added);
        assert!(get("empty.txt").blocks.is_empty());
        assert_eq!(get("nonl.txt").counts(), (1, 0));
        assert_eq!(get("q\"uote.txt").counts(), (2, 0));
    }
}
