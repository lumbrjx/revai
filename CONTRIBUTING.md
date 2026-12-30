# Contributing

Thank you for helping. Small, focused changes are the easiest to review.
For a big change, open an issue first so we can agree on the shape.

## Build and test

The viewer is in Rust (`src/`). The Neovim plugin is in Lua (`lua/` and
`plugin/`). Both read the same notes format.

```
cargo build
cargo test
```

Neovim tests, run from the repo root. Each one prints a count and exits
with an error on a failure.

```
nvim --headless -u NONE --cmd "set rtp+=." -l nvim/test/review.lua
nvim --headless -u NONE --cmd "set rtp+=." -l nvim/test/run.lua
```

To run one file of the first set, add its name, for example `scope`.

## Rules

- Write the failing test first, then the code.
- Run the Rust and the Neovim tests before you open a pull request.
- Lua tests must never touch your real tmux server, clipboard,
  microphone or network. Use fake programs first on `PATH`, and private
  tmux sockets (`tmux -L <name> -f /dev/null`).
- When behaviour changes, update `README.md`. When a change settles a
  choice, note it in `docs/decisions.md`.
- The plugin never installs or downloads anything.

## Commit messages

One short line: a type, a colon, then what changed.

```
feat: add a story map
fix: keep the story position after a restart
```

Types in use: `feat`, `fix`, `docs`, `chore`, `update`.
