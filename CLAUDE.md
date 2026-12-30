# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

revai shows a code change with the reasons beside it. It has two parts that share one notes format:

- A Rust terminal viewer (`src/`, binary `revai`): diff, word marks, reason cards, story map, Play mode.
- A pure Lua Neovim plugin (`lua/`, `plugin/`, tests in `nvim/test/`): inline review mode, notes to Claude, a story walk and voice notes. No Rust is needed for it, except `:Revai` which opens the viewer in a float.

revai itself makes no AI calls. The agent that did the work writes the notes, with the skill in `agent/skills/revai/` (`SKILL.md` and `example.json` define the notes format).

## Commands

Rust:

```
cargo build
cargo test --offline -q                # all tests
cargo test --offline -q <name>         # one test, by name part
cargo test --offline --test cli        # one file in tests/ (cli, skill)
cargo install --path .                 # install the revai binary
```

Neovim plugin (run from the repo root; each prints `N passed, M failed` and exits non-zero on a failure):

```
nvim --headless -u NONE --cmd "set rtp+=." -l nvim/test/review.lua               # all review, notes, story, voice tests
nvim --headless -u NONE --cmd "set rtp+=." -l nvim/test/review.lua <module>      # one file of nvim/test/review/ by name, e.g. scope
nvim --headless -u NONE --cmd "set rtp+=." -l nvim/test/run.lua                  # the older :Revai float tests
```

`nvim/test/review/visual.sh <repo> <file> [line]` and `check_notes.sh <repo> <file> <line>` run the plugin inside a private tmux for a real look. `check_notes.sh` works on a copy of the repo.

## Rust architecture

Data flows one way: `git.rs` runs git and picks the changes (`Source`: work tree, staged, a commit, or a range), `unidiff.rs` parses the text into files, blocks and lines, `notes.rs` loads and checks the agent's notes (`.revai/notes/<id>.json`) and matches them to blocks, then `ui/view.rs` merges both into the display model that `ui/render.rs` draws with ratatui.

- `ui/state.rs` holds keys, selection, flip and jumps with no drawing. `ui/render.rs` is the big file and only draws.
- Slow work never blocks a draw: `ui/lookup.rs` (where is this name defined) and `ui/colors.rs` (tree-sitter colours) run in workers. `syntax.rs` parses the whole file and colours only the diff lines. `proc.rs` runs external commands with a timeout.
- `storymap/` is pure: step info in, text lines and colour spans out (`tree.rs`, `graph.rs`, `layout.rs`, `text.rs`). Notes carry the story steps and the links between them.
- `worddiff.rs` and `blockview.rs` produce the word marks and the rows of one block.
- `config.rs` reads `~/.config/revai/config.toml`. Every key is optional.

## Neovim plugin architecture (`lua/revai/`)

`init.lua` has `setup(opts)` which calls the `setup` of `review`, `notes`, `story` and `voice`; `keys = false` turns every default mapping off. `plugin/revai.lua` defines `:Revai`, `:RevaiReview`, `:RevaiNote`, `:RevaiStory`, `:RevaiVoice`.

- `review/`: the diff is computed in Lua from `git show <base>:<file>` (`base.lua`, `blocks.lua`, `words.lua`), drawn with extmarks (`render.lua`) and a custom `statuscolumn` (`gutter.lua`). Block kinds: `added`, `removed`, `format`, `edit` (at least half the words are shared), `replace`. Views: diff, after, before. The before view hides new rows with `conceal_lines` and the buffer is read only. `init.lua` is the controller (80 ms debounce, recompute when `changedtick` changes). `walk.lua` jumps between changed blocks over all repos under the folder Neovim was opened in. `scope.lua` and `scope_ui.lua` keep the list of muted folders. The base is `HEAD` or a name set with `:RevaiReview base <name>`, resolved per repo as the merge base.
- `notes/`: notes to Claude, stored in `<repo>/.revai/review/notes.json` (written through a temp file and a rename, reloaded before every change). `export.lua` writes `.revai/review.md`. `send.lua` types one fixed line into the tmux window of Claude, so note text never goes through tmux. Fallback is `wl-copy`.
- `story/`: reads the story (and its `links`) from `.revai/notes/*.json` and saves reviewed state in `.revai/review/story-<id>.json`. `story/map/` is a pure Lua port of `src/storymap/` (text, layout, tree, graph; the Rust tests are the spec). `panel.lua` shows it: the tree in a side panel under the file browser, the graph in a float.
- `voice/`: records and transcribes with configurable command lists (default `pw-record` and `whisper-cli`). The plugin never installs or downloads anything.

`.revai/` is added once to `.git/info/exclude` and is never committed.

## Rules for tests and changes

- Lua tests must never touch the real tmux server, the real clipboard (`wl-copy`), the microphone or the network. Use fake executables first on `PATH` and private tmux sockets (`tmux -L <name> -f /dev/null`).
- Write the failing test first, and run the Lua suite and `cargo test` before calling a change done.
- `docs/decisions.md` records the rulings and their known costs for every feature. Add a section there when a feature settles a choice. `README.md` documents all user visible behaviour, so update it with the feature.
- Replies and files written for the owner avoid em dashes and en dashes.
