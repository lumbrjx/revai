//! A worker that answers "where is this name?" and "show me this file",
//! so the screen never waits for git or the parser.

use crate::git::{Repo, Source};
use crate::nav::{Symbol, lookup};
use std::sync::mpsc::{Receiver, Sender, channel};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Req {
    /// Look up `name`; `near` is the file that was clicked.
    Symbol { name: String, near: String },
    /// Read a whole file, for the file view.
    File { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resp {
    Symbol(String, Symbol),
    /// The file's text on the "after" side, or `None` if it cannot be read.
    File(String, Option<String>),
}

/// Start the worker. It answers requests in order and ends when the
/// sender is dropped or nobody listens any more.
pub fn spawn(repo: Repo, src: Source) -> (Sender<Req>, Receiver<Resp>) {
    let (req_tx, req_rx) = channel::<Req>();
    let (resp_tx, resp_rx) = channel::<Resp>();
    std::thread::spawn(move || {
        for req in req_rx {
            let resp = match req {
                Req::Symbol { name, near } => {
                    let s = lookup(&repo, &src, &name, &near);
                    Resp::Symbol(name, s)
                }
                Req::File { path } => {
                    let text = repo.sides(&src, None, Some(&path)).1;
                    Resp::File(path, text)
                }
            };
            if resp_tx.send(resp).is_err() {
                return;
            }
        }
    });
    (req_tx, resp_rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn repo_with_files() -> (tempfile::TempDir, Repo) {
        let d = tempfile::tempdir().unwrap();
        let ok = std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(d.path())
            .status()
            .unwrap()
            .success();
        assert!(ok);
        std::fs::write(d.path().join("a.go"), "package x\nfunc add() {}\n").unwrap();
        std::fs::write(d.path().join("b.go"), "package x\nfunc g() { add() }\n").unwrap();
        let r = Repo::discover(d.path()).unwrap();
        (d, r)
    }

    #[test]
    fn answers_symbol_and_file_requests() {
        let (_d, repo) = repo_with_files();
        let (tx, rx) = spawn(repo.clone(), Source::Worktree);
        tx.send(Req::Symbol {
            name: "add".into(),
            near: "b.go".into(),
        })
        .unwrap();
        tx.send(Req::File {
            path: "a.go".into(),
        })
        .unwrap();
        tx.send(Req::File {
            path: "nope.go".into(),
        })
        .unwrap();
        let wait = Duration::from_secs(10);
        match rx.recv_timeout(wait).unwrap() {
            Resp::Symbol(name, s) => {
                assert_eq!(name, "add");
                assert_eq!(s, lookup(&repo, &Source::Worktree, "add", "b.go"));
                assert_eq!(s.defs.len(), 1);
            }
            other => panic!("expected a symbol, got {other:?}"),
        }
        assert_eq!(
            rx.recv_timeout(wait).unwrap(),
            Resp::File("a.go".into(), Some("package x\nfunc add() {}\n".into()))
        );
        assert_eq!(
            rx.recv_timeout(wait).unwrap(),
            Resp::File("nope.go".into(), None)
        );
    }

    #[test]
    fn worker_ends_when_the_sender_is_dropped() {
        let (_d, repo) = repo_with_files();
        let (tx, rx) = spawn(repo, Source::Worktree);
        drop(tx);
        assert!(rx.recv_timeout(Duration::from_secs(10)).is_err());
    }
}
