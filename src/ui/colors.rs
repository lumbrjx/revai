//! Syntax colors made in the background, so the first draw never waits.

use crate::git::{Repo, Source};
use crate::syntax::{LineColors, color_lines, lang_for};
use crate::unidiff::FileDiff;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// Colors for one file: old side and new side, each by line number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileColors {
    pub old: Option<LineColors>,
    pub new: Option<LineColors>,
}

/// One file to color.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub file: usize,
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub old_lines: Vec<(u32, u32)>,
    pub new_lines: Vec<(u32, u32)>,
}

/// One job per text file whose language we know (by extension; files
/// with no extension are checked by their first line in the worker).
pub fn jobs(files: &[FileDiff]) -> Vec<Job> {
    let mut out = Vec::new();
    for (i, f) in files.iter().enumerate() {
        if f.binary || f.blocks.is_empty() {
            continue;
        }
        let name = f.path();
        let has_ext = name.rsplit('/').next().is_some_and(|n| n.contains('.'));
        if has_ext && lang_for(name, "").is_none() {
            continue;
        }
        let span = |pick: fn(&crate::unidiff::DiffLine) -> Option<u32>| {
            f.blocks
                .iter()
                .filter_map(|b| {
                    let nums: Vec<u32> = b.lines.iter().filter_map(pick).collect();
                    Some((*nums.iter().min()?, *nums.iter().max()?))
                })
                .collect::<Vec<_>>()
        };
        out.push(Job {
            file: i,
            old_path: f.old_path.clone(),
            new_path: f.new_path.clone(),
            old_lines: span(|l| l.old_no),
            new_lines: span(|l| l.new_no),
        });
    }
    out
}

fn run_job(repo: &Repo, src: &Source, job: &Job) -> Option<FileColors> {
    let (old, new) = repo.sides(src, job.old_path.as_deref(), job.new_path.as_deref());
    let path = job.new_path.as_deref().or(job.old_path.as_deref())?;
    let first = new
        .as_deref()
        .or(old.as_deref())
        .and_then(|t| t.lines().next())
        .unwrap_or("");
    let lang = lang_for(path, first)?;
    let side = |text: Option<String>, lines: &[(u32, u32)]| {
        text.and_then(|t| color_lines(lang, &t, lines))
    };
    Some(FileColors {
        old: side(old, &job.old_lines),
        new: side(new, &job.new_lines),
    })
}

/// Color files on a thread. Before each job, the file in `want` goes
/// first if it is still queued. Ends when done or when the receiver is
/// dropped.
pub fn spawn(
    repo: Repo,
    src: Source,
    jobs: Vec<Job>,
    want: Arc<AtomicUsize>,
) -> Receiver<(usize, FileColors)> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut queue = jobs;
        while !queue.is_empty() {
            let w = want.load(Ordering::Relaxed);
            let i = queue.iter().position(|j| j.file == w).unwrap_or(0);
            let job = queue.remove(i);
            if let Some(c) = run_job(&repo, &src, &job)
                && tx.send((job.file, c)).is_err()
            {
                return;
            }
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unidiff::parse;
    use std::process::Command;

    #[test]
    fn jobs_skip_binary_and_unknown_languages() {
        let d = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -3,2 +3,3 @@\n x\n+y\n z\n\
diff --git a/b.txt b/b.txt\n--- a/b.txt\n+++ b/b.txt\n@@ -1 +1 @@\n-a\n+b\n\
diff --git a/c.png b/c.png\nBinary files a/c.png and b/c.png differ\n";
        let j = jobs(&parse(d));
        assert_eq!(j.len(), 1, "{j:?}");
        assert_eq!(j[0].file, 0);
        assert_eq!(j[0].new_lines, vec![(3, 5)]);
        assert_eq!(j[0].old_lines, vec![(3, 4)]);
    }

    fn sh(dir: &std::path::Path, args: &[&str]) {
        let ok = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    #[test]
    fn worker_colors_the_wanted_file_first() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        sh(p, &["init", "-q", "-b", "main"]);
        for n in ["a", "b", "c"] {
            std::fs::write(p.join(format!("{n}.rs")), "fn x() {}\n").unwrap();
        }
        sh(p, &["add", "."]);
        sh(p, &["commit", "-qm", "c"]);
        for n in ["a", "b", "c"] {
            std::fs::write(p.join(format!("{n}.rs")), "fn y() {}\n").unwrap();
        }
        let repo = Repo::discover(p).unwrap();
        let files = parse(&repo.diff(&Source::Worktree).unwrap());
        let rx = spawn(
            repo,
            Source::Worktree,
            jobs(&files),
            Arc::new(AtomicUsize::new(2)),
        );
        let got: Vec<(usize, FileColors)> = rx.iter().collect();
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].0, 2);
        let new = got[0].1.new.as_ref().unwrap();
        assert!(new.contains_key(&1), "{new:?}");
        assert!(got[0].1.old.is_some());
    }
}
