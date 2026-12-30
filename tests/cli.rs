//! End-to-end checks of the `revai` binary (paths that never reach the screen).

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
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
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

fn repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-q", "-b", "main"]);
    fs::write(d.path().join("a.txt"), "1\n").unwrap();
    git(d.path(), &["add", "."]);
    git(d.path(), &["commit", "-qm", "one"]);
    d
}

fn notes_json(id: &str, created: &str, title: &str, file: &str) -> String {
    format!(
        r#"{{"id":"{id}","created":"{created}","title":"{title}","source":{{"kind":"worktree"}},
"why":"w","blocks":[{{"file":"{file}","line":1,"anchor":"","reason":"r"}}],"words":[]}}"#
    )
}

fn put(dir: &Path, id: &str, created: &str, title: &str, file: &str) {
    let n = dir.join(".revai/notes");
    fs::create_dir_all(&n).unwrap();
    fs::write(
        n.join(format!("{id}.json")),
        notes_json(id, created, title, file),
    )
    .unwrap();
}

fn revai(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_revai"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn ls_lists_ids_newest_first() {
    let d = repo();
    put(
        d.path(),
        "old1",
        "2026-12-01T00:00:00Z",
        "first job",
        "a.txt",
    );
    put(
        d.path(),
        "new1",
        "2026-12-14T00:00:00Z",
        "second job",
        "a.txt",
    );
    let o = revai(d.path(), &["ls"]);
    assert!(o.status.success(), "{}", err(&o));
    let lines: Vec<String> = out(&o).lines().map(String::from).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("new1") && lines[0].contains("second job"));
    assert!(lines[1].contains("old1"));
}

#[test]
fn ls_with_no_notes() {
    let d = repo();
    let o = revai(d.path(), &["ls"]);
    assert!(o.status.success());
    assert!(out(&o).contains("No notes yet"));
}

#[test]
fn open_without_notes_explains() {
    let d = repo();
    let o = revai(d.path(), &[]);
    assert_eq!(o.status.code(), Some(2));
    let e = err(&o);
    assert!(
        e.contains("/revai") && e.contains("revai --diff"),
        "{e}"
    );
}

#[test]
fn invalid_notes_exit_2() {
    let d = repo();
    put(
        d.path(),
        "bad1",
        "2026-12-14T00:00:00Z",
        "t",
        "../etc/passwd",
    );
    let o = revai(d.path(), &["bad1"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("invalid"), "{}", err(&o));
}

#[test]
fn unknown_id_exit_2() {
    let d = repo();
    let o = revai(d.path(), &["zzzz"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("zzzz"), "{}", err(&o));
}

#[test]
fn outside_a_repo_exit_2() {
    let d = tempfile::tempdir().unwrap();
    let o = revai(d.path(), &["ls"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("not a git repository"), "{}", err(&o));
}

#[test]
fn open_without_a_terminal_fails_cleanly() {
    let d = repo();
    put(d.path(), "ok01", "2026-12-14T00:00:00Z", "t", "a.txt");
    fs::write(d.path().join("a.txt"), "2\n").unwrap();
    for args in [&["ok01"][..], &["--diff"][..]] {
        let o = revai(d.path(), args);
        assert_eq!(o.status.code(), Some(2));
        assert!(err(&o).contains("terminal"), "{}", err(&o));
    }
}

#[test]
fn ls_warns_about_broken_notes_files() {
    let d = repo();
    put(
        d.path(),
        "good",
        "2026-12-14T00:00:00Z",
        "fine job",
        "a.txt",
    );
    put(
        d.path(),
        "bad1",
        "2026-12-15T00:00:00Z",
        "t",
        "../etc/passwd",
    );
    let o = revai(d.path(), &["ls"]);
    assert!(o.status.success());
    assert!(out(&o).contains("good") && !out(&o).contains("bad1"));
    let e = err(&o);
    assert!(e.contains("skipped") && e.contains("bad1"), "{e}");
}
