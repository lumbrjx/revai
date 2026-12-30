//! Command line: `revai [id] [--play]`, `revai ls`, `revai --diff`.

use clap::{Parser, Subcommand};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Open { id: Option<String>, play: bool },
    Ls,
    Diff,
}

#[derive(Parser)]
#[command(
    name = "revai",
    version,
    about = "Read code changes with the reasons beside them",
    args_conflicts_with_subcommands = true
)]
struct Args {
    /// Notes id to open (default: the newest notes in this repo)
    id: Option<String>,
    /// Show a marked diff of uncommitted changes, with no notes
    #[arg(long, conflicts_with = "id")]
    diff: bool,
    /// Start playing the story from step 1
    #[arg(long, conflicts_with = "diff")]
    play: bool,
    #[command(subcommand)]
    sub: Option<Sub>,
}

#[derive(Subcommand)]
enum Sub {
    /// List notes in this repo, newest first
    Ls,
}

pub fn parse_from<I: IntoIterator<Item = String>>(args: I) -> Result<Command, clap::Error> {
    let a = Args::try_parse_from(args)?;
    Ok(match (a.sub, a.diff) {
        (Some(Sub::Ls), _) => Command::Ls,
        (None, true) => Command::Diff,
        (None, false) => Command::Open {
            id: a.id,
            play: a.play,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Command, clap::Error> {
        parse_from(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn cli_parses() {
        assert_eq!(
            p(&["revai"]).unwrap(),
            Command::Open {
                id: None,
                play: false
            }
        );
        assert_eq!(
            p(&["revai", "a3f9"]).unwrap(),
            Command::Open {
                id: Some("a3f9".into()),
                play: false
            }
        );
        assert_eq!(
            p(&["revai", "a3f9", "--play"]).unwrap(),
            Command::Open {
                id: Some("a3f9".into()),
                play: true
            }
        );
        assert_eq!(
            p(&["revai", "--play"]).unwrap(),
            Command::Open {
                id: None,
                play: true
            }
        );
        assert_eq!(p(&["revai", "ls"]).unwrap(), Command::Ls);
        assert_eq!(p(&["revai", "--diff"]).unwrap(), Command::Diff);
    }

    #[test]
    fn id_and_diff_together_is_an_error() {
        assert!(p(&["revai", "a3f9", "--diff"]).is_err());
        assert!(p(&["revai", "--play", "--diff"]).is_err());
    }
}
