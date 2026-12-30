use anyhow::{Context, bail};
use revai::cli::{Command, parse_from};
use revai::config::Config;
use revai::git::{Repo, Source};
use revai::notes::{self, NotesError};
use revai::ui::colors;
use revai::ui::render::Theme;
use revai::ui::state::State;
use revai::ui::view::build_view;
use revai::{ui, unidiff};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

fn main() -> ExitCode {
    let cmd = match parse_from(std::env::args()) {
        Ok(c) => c,
        Err(e) => e.exit(),
    };
    match run(cmd) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("revai: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run(cmd: Command) -> anyhow::Result<()> {
    let cwd = std::env::current_dir().context("cannot read the current folder")?;
    let repo = Repo::discover(&cwd)?;
    match cmd {
        Command::Ls => {
            warn_broken(&repo.root);
            let all = notes::list(&repo.root);
            if all.is_empty() {
                println!("No notes yet. Ask your agent to run /revai.");
            }
            for n in all {
                let date: String = n.created.chars().take(10).collect();
                println!("{}  {}  {}", n.id, date, n.title);
            }
            Ok(())
        }
        Command::Open { id, play } => {
            let notes = match id {
                Some(id) => notes::load(&repo.root, &id)?,
                None => {
                    warn_broken(&repo.root);
                    notes::latest(&repo.root).map_err(|e| match e {
                    NotesError::NotFound(_) => anyhow::anyhow!(
                        "no notes in this repo yet. Ask your agent to run /revai, or use `revai --diff` to see the changes without notes"
                    ),
                    other => other.into(),
                    })?
                }
            };
            let files = unidiff::parse(&repo.diff(&notes.source)?);
            open(
                build_view(Some(&notes), &files),
                repo,
                notes.source,
                &files,
                play,
            )
        }
        Command::Diff => {
            let files = unidiff::parse(&repo.diff(&Source::Worktree)?);
            if files.is_empty() {
                bail!("no uncommitted changes to show");
            }
            open(
                build_view(None, &files),
                repo,
                Source::Worktree,
                &files,
                false,
            )
        }
    }
}

fn open(
    view: ui::view::View,
    repo: Repo,
    source: Source,
    files: &[unidiff::FileDiff],
    play: bool,
) -> anyhow::Result<()> {
    let mut view = view;
    if let Ok(cwd) = std::env::current_dir() {
        view.place = revai::git::place_label(&repo.root, &cwd);
    }
    let cfg = Config::load(None)?;
    let theme = Theme::detect(cfg.ui.icons, cfg.ui.syntax);
    let mut state = State::new(view, cfg.ui.animate, cfg.ui.flip_ms);
    if play {
        state.start_play(std::time::Instant::now());
    }
    // Syntax colors are made in the background; the first draw never waits.
    let feed = theme.syntax.then(|| {
        let want = Arc::new(AtomicUsize::new(0));
        let rx = colors::spawn(
            repo.clone(),
            source.clone(),
            colors::jobs(files),
            want.clone(),
        );
        (rx, want)
    });
    // Name lookups and file reads run in the background too. Play needs the reads with the
    // mouse off as well.
    let lookup = Some(ui::lookup::spawn(repo, source));
    ui::run(state, theme, feed, lookup, cfg.ui.mouse)
}

/// Tell the user about notes files we cannot read, so a broken newest
/// file does not silently hand them an older job.
fn warn_broken(root: &std::path::Path) {
    for p in notes::problems(root) {
        eprintln!("revai: skipped broken notes file {p}");
    }
}
