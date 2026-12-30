# revai

Read code changes with the reasons beside them.

![revai showing a diff with reasons, a story walk, a story map and the Neovim review mode](docs/media/demo.gif)

The same kind of review inside Neovim only. The plugin needs no binary:

![the Neovim plugin: review mode, before and after, the story and its map, and a note sent back to the agent](docs/media/neovim.gif)

revai shows a diff in the terminal or in Neovim. Beside each block of
changes it shows why the change was made. The agent that did the work
writes those reasons. revai itself makes no AI calls and needs no API key.

- **Reasons beside the code**, with the changed words marked.
- **Play**: the change told as a story, one step and one reason at a time.
- **Story map**: which change affects which.
- **Show**: have any code explained to you, step by step, even when
  nothing changed. See [Show](#show-have-code-explained-to-you).
- **Click a name** to read its definition without leaving the diff.
- **Neovim plugin** in pure Lua: review mode in your real files, notes
  back to your agent, a story walk and voice notes.

## How it works

1. An agent changes your code.
2. You ask it to run `/revai`. It writes a notes file and says an ID,
   like `a3f9`.
3. You read it with `revai a3f9`, or in Neovim.

The skill can open the viewer for you:

| You type | The notes open |
|---|---|
| `/revai cli` | in the terminal viewer, in a new tmux window |
| `/revai nvim` | in Neovim, with no tmux window |
| `/revai` | where you are: the Neovim around the agent, else tmux |

When it cannot open them, it tells you the command to run. Add `show`
and what you want to understand to have code explained instead.

## Show: have code explained to you

`show` is for code you want to understand, changed or not. Say what you
want to see. You do not need to know the name of a function.

```
/revai nvim show how uploads are retried
/revai nvim show buf_copy
/revai cli show the config loading
```

The agent finds the code, starts at the parent function, then follows
the order the code runs in. Each step is a few lines of code, with why
you are looking there and what those lines do. It needs no diff and it
changes no code. `review` is the default, and is the notes on a change
described above.

**In Neovim** the walk runs in your real files, with the explanation
above the code and the list of steps in a side panel. If you are in a
terminal or a side panel, the code opens in another window.

| Key | Command | Does |
|---|---|---|
| `<leader>vj` | `:RevaiStory next` | Next step |
| `<leader>vk` | `:RevaiStory prev` | Previous step |
| `<leader>vm` | | Show or hide the list of steps |
| `<leader>vw` | `:RevaiStory toggle` | Stop the walk, or start it again |

The keys come with `require("revai").setup()`.

**In the terminal** each step shows the whole file with the lines of the
step tinted. `space` goes on, `b` goes back, `m` opens the story map,
`j` and `k` scroll, `esc` stops.

## Requirements

- `git`.
- A true color terminal for code colors and soft backgrounds. Without
  one, revai uses plain colors.
- An agent that can read a skill and write a file. The skill is written
  for Claude Code.
- To build from source: Rust 1.90 or newer and a C compiler.
- For the Neovim plugin: Neovim 0.11 or newer.
- Optional: tmux. `/revai cli` uses it to open a window, and the plugin
  uses it to send your notes to the agent. For the mouse inside tmux,
  add `set -g mouse on` to your `tmux.conf`.

## Install

### 1. The viewer

On Linux x86_64 you can take the built program from the
[latest release](https://github.com/lumbrjx/revai/releases/latest).
It is a static build, so it needs no system libraries.

```
tar xzf revai-*-x86_64-linux.tar.gz
install -Dm755 revai-*-x86_64-linux/revai ~/.local/bin/revai
```

Or build it from source:

```
cargo install --locked --git https://github.com/lumbrjx/revai
```

### 2. The skill

The skill is how your agent learns `/revai`. Copy it into your agent's
skills folder. For Claude Code, from a clone of this repo or from the
unpacked release:

```
mkdir -p ~/.claude/skills
cp -r agent/skills/revai ~/.claude/skills/
```

### 3. The Neovim plugin (optional)

With lazy.nvim:

```lua
{ "lumbrjx/revai", opts = {} }
```

`opts = {}` sets up every part with its default keys. Use
`opts = { keys = false }` for the commands without any keys.

Without a plugin manager:

```
git clone https://github.com/lumbrjx/revai \
  ~/.local/share/nvim/site/pack/plugins/start/revai
```

Then add `require("revai").setup()` to your `init.lua`.

## Quick start

Try the viewer with no agent. In any repo with uncommitted changes:

```
revai --diff
```

With an agent: let it change some code, then type `/revai cli` (or
`/revai nvim`) in the same session.

## Commands

| Command | Does |
|---|---|
| `revai <id>` | Open the notes with that ID |
| `revai` | Open the newest notes for this repo |
| `revai <id> --play` | Open the notes already playing the story (the skill uses this) |
| `revai ls` | List IDs, dates and titles |
| `revai --diff` | Marked diff of uncommitted changes, no notes |

Notes live in `.revai/notes/<id>.json` in your repo. The skill adds
`.revai/` to `.git/info/exclude` so they are never committed.

## Reading the screen

- Code has syntax colors in C, C++, Go, Java, JavaScript, TypeScript,
  Python, Rust, Lua, TOML, JSON and Bash. Changes show by row tint:
  green for added, red for removed, amber for changed, with a stronger
  tint on the words that changed. Colors appear a moment after the
  diff opens; big files are colored too.
- Unchanged lines are softer and never move.
- After shows only the new code. Before shows only the old code.
  `space` flips between them. `d` shows both, git style.
- Added lines are green with `+`. On Before they leave an empty slot.
- Removed lines are red with `-`. On After they leave an empty slot.
- A changed line sits on a tinted row. The changed words are green
  on After and red on Before.
- The Changes row lists each change: `+1 line`, `max: 10 -> 20`.
- On a wide screen the note sits beside the code. Otherwise it sits
  above it.
- A block with no note says `No note for this block.`
- A note that no longer matches the code is shown dim and marked
  `stale`.
- With only one file, the file list is hidden and `tab` does nothing.
- The top shows where you are: the repo folder, plus the folder inside
  it when you start revai from a sub folder, like `shop/integrations`.
- Each file in the list takes two lines: its name, then its folder.
  A long folder loses its start (`…`), never its end.

## Keys

| Key | Does |
|---|---|
| `j` `k` | Scroll (or move in the file list). The block at the top, marked `▶`, is the one `space`, `d` and `enter` act on |
| `tab` | Switch between file list and diff |
| `]f` `[f` | Next or previous file |
| `]b` `[b` | Next or previous block |
| `space` | Flip the block between Before and After |
| `d` | Classic two-line git view for this block |
| `p` | Play the story: step by step, the change types itself in. In Play: `space` next, `b` back, `r` replay, `esc` stop |
| `m` | Open the story map (also in Play). In the map: `j` `k` move between steps, `enter` plays from that step, `esc` or `m` closes |
| `enter` or `1` to `9` | Jump to a place a note points to |
| `esc` | Go back, or close the words list |
| `w` | Words list |
| `q` | Quit |

## Story map

`m` opens a map of the story: which step affects which. It shows boxes
joined by lines when they fit the window, and a tree when they do not.
The step Play is on has `▶`, the steps done have `✓`, the steps to come
have `○`. `j` `k` move between steps and `enter` plays from that step.

```
✓ 1  src/util.rs
│    lines 6 to 9
│    adds clamp, limits x to lo..hi
├─ ▶ 2  src/main.rs
│       ↳ main calls clamp
│       line 4
│       uses clamp on the printed value
└─ ○ 3  README.md
        ↳ the docs describe clamp
        lines 1 to 2
        mentions clamp
```

```
                     ┌────────────────────────────┐
                     │ ✓ 1  src/util.rs           │
                     │ lines 6 to 9               │
                     │ adds clamp, limits x to    │
                     │ lo..hi                     │
                     └──────────────┬─────────────┘
                        ┌───────────┴────────────────────┐
                        ▼ main calls clamp               ▼ the docs d...
         ┌────────────────────────────┐   ┌────────────────────────────┐
         │ ▶ 2  src/main.rs           │   │ ○ 3  README.md             │
         │ line 4                     │   │ lines 1 to 2               │
         │ uses clamp on the printed  │   │ mentions clamp             │
         │ value                      │   └────────────────────────────┘
         └────────────────────────────┘

1 -> 2  main calls clamp
1 -> 3  the docs describe clamp
```

The agent writes the links in the notes, next to the story:

```json
"links": [
  { "from": 1, "to": 2, "why": "main calls clamp" }
]
```

- `from` and `to` are step numbers, counted from 1, as the Play card
  shows them. The link means: step `from` affects step `to`.
- revai never guesses a link. A link that points at a missing step, at
  its own step, or back so that it would close a loop is left out.
- A step that several steps affect hangs under the lowest of them. The
  other links are listed on it (tree) or drawn into its box (graph).
- Lines of different groups never join. A line that crosses another one
  goes on, and the other is cut (`──│──`), so a junction (`├ ┤ ┬ ┴ ┼`)
  always means a real join.
- No `links` key in the notes: the steps are shown in a chain, in story
  order, each with its "why", and the map title says "story order". An
  empty list (`"links": []`) means the steps are independent: no lines.
  The agent's links are used only with the agent's own story.

## Play without typing

Play types the change in by default. To make each step swap its rows
from Before to After at once, set this in `~/.config/revai/config.toml`:

```toml
[ui]
animate = false
```

## Mouse

| Do | Result |
|---|---|
| Wheel over the diff | Scroll 3 lines per notch. The block at the top is the one `space` flips. |
| Wheel over the file list | Move to the next or previous file |
| Click a file in the list | Open it |
| Rest the pointer on a name (250 ms), or click it | Open the panel for that name |
| Click a path in the panel | Jump there in the review pane |
| Wheel over the panel | Scroll the panel |

The panel leads with the **original definition**, the whole function in
color, never the place you clicked. Below it, in orange, are the places
that use the name. If several things share the name, `‹ 1 of 3 ›` steps
through them (click the arrows, or press `,` and `.`).

While a name is open, the file list marks the files that define it
(purple, `◆`) and the files that use it (orange, `→N`). The title of the
file on screen takes the same mark and color.

A jump into a changed block goes to that block. A jump anywhere else shows
the whole file in the diff box, with colors; names in it are clickable too.
`esc` goes back one place and keeps the name open. With nowhere to go back
to, `esc` closes the panel.

This works for C, C++, Go, Java, JavaScript, TypeScript, Python, Rust and
Lua. It finds names by search, like GitHub does: it matches the name, not
the type, and finds nothing for libraries outside the repo (the panel says
so). Hover and click do nothing during Play or while the words popup is
open; the wheel still scrolls.

Turning the mouse on means selecting text to copy needs Shift+drag. Inside
tmux, `set -g mouse on` is needed. `[ui] mouse = false` turns it all off.

## Config

`~/.config/revai/config.toml`. Every key is optional.

```toml
[ui]
animate = true    # flip animation
flip_ms = 300     # how long it takes
icons = "plain"   # or "nerd"
syntax = true     # code colors (true color terminals)
mouse = true      # wheel, clicks and hover
```

Soft line backgrounds need a true-color terminal. Without one,
revai uses plain colors.

## Neovim

The plugin has two sides. `:Revai` opens the terminal viewer in a
floating window, so it needs `revai` on your PATH. Review mode, notes,
the story walk and voice are pure Lua and do not need it.

`:Revai` opens the newest notes and `:Revai a3f9` opens one by ID. Add
`--play` (`:Revai a3f9 --play`) to open it already playing the story.
Run `:checkhealth revai` if it does not open. Inside Neovim the viewer
is a terminal window, so it uses your terminal colors, not your
colorscheme.

### Review mode (pure Lua)

Needs `git`. No `revai` program is needed.
To set up review mode alone, use `require("revai.review").setup()`.

`<leader>gm` switches review mode on and off. It shows the changes of the file against `HEAD`, inline, in the real buffer:

- red rows are the old lines, green rows are the new lines;
- a **yellow** row is a line that only changed a little inside. The deleted words show in red, struck out, and the new words in green;
- a change that only moved spaces or line breaks stays plain, with a grey note `format only`;
- a thin bar beside the numbers (`╭ │ ╰`) shows the block the cursor is in.

`<leader>gb` turns only the block under the cursor: first to the new code with no colours, then to the old code with no colours (the file is read only while it shows), then back to the diff. The rest of the file stays in the diff. The block keeps its view while the cursor moves. It goes back when you turn another block, when you give the whole file a view, or when you edit the text. The status line says `block after` or `block before`.
`<leader>gB` cycles the whole file through three views: `diff`, `after` (the real code, no colours) and `before` (the old code in place of the new, no colours, read only, and the old rows have no line numbers). A message names the view on every change, and `vim.g.revai_review_view` holds its name for the status line.
`<leader>gc` opens the scope picker (see below).
`<leader>j` and `<leader>k` jump to the next and the previous changed block, in all files.
`:RevaiReview [on|off|toggle|cycle|diff|after|before|base <name>|scope]` does the same (`cycle` is the whole-file cycle) from the command line.

`:RevaiReview base main` compares with another base instead of `HEAD`: a branch, a tag or a commit (`HEAD~3` works too). Use it when Claude commits as it goes, so `HEAD` already holds its work.
A name like `main` means the point where your branch left `main`, as a pull request shows it. Later commits on `main` do not appear as changes.
Your commits and your unsaved edits both count as changes. `<leader>j` and `<leader>k` use the same base.
`:RevaiReview base` with no name goes back to `HEAD`. Switching review mode off does the same. `vim.g.revai_review_base` holds the name while one is set, for the status line.

**Many repos in one folder.** `<leader>j` and `<leader>k` walk every repo under the folder Neovim was opened in: the repo of that folder, and each repo one folder below it (submodules, or repos the big repo does not know). Each repo uses its own base. A file outside that folder walks only its own repo.
`:RevaiReview scope` lists the folders with changes. Enter turns one on or off, `q` closes. A folder that is off is skipped by `<leader>j` and `<leader>k`, and the choice is saved in `.revai/review/scope.json` (git-ignored). A folder you open yourself still shows its colours. `vim.g.revai_review_muted` holds how many are off, for the status line.
A folder that is on stays on: a repo Claude starts editing is never hidden by accident.

`setup()` takes `keys = false` (no mappings), `threshold` (share of words that must stay for a yellow row, default `0.5`) and `tree = false` (do not open the neo-tree git status list).
While review mode is on, the window gets its own `statuscolumn`, a one-slot sign column and no relative numbers. They come back when it is switched off.

### Notes to Claude, story walk and voice

Use `require("revai").setup()` instead of `require("revai.review").setup()` to set up all four parts at once.
`setup({ keys = false })` creates no mappings. Each part also takes its own table, for example `setup({ voice = { model = "~/models/ggml-small.en.bin" } })`.
All keys below start with `<leader>v`.

**Notes.** `<leader>vn` on a line (or on selected lines) opens a small box. Press `<Esc>`, then `<Enter>` (or `ZZ`) to save the note. `q`, `<Esc>` again or `ZQ` cancels. `<C-s>` also saves, but only where it is free: it never reaches Neovim when it is your tmux prefix.
A saved note shows `✎` in the sign column and follows its line when the file changes. If the code is gone, the sign is a red `?`.
`<leader>vl` lists the notes (Enter jumps, `d` deletes), `<leader>vd` deletes the note on this line.
`<leader>vs` writes all unsent notes to `.revai/review.md` and types one line into the tmux window of Claude:
`Please fix the review notes in @<path>/.revai/review.md`. The note text is never typed through tmux.
The window is the one whose name contains `claude` (setting `notes = { target = "claude" }`), in your current tmux session. If there are several, you pick once, and the picker shows each window's number, name, the name of the Claude session (the pane title Claude Code sets, for example `Interactive Claude Code Neovim plugin`) and its folder. The choice is kept until Neovim closes. `:RevaiNote target` asks again, and the message after a send says which session got the notes. The window Neovim itself runs in is never offered.
Outside tmux, or with no such window, the line is copied with `wl-copy`. `notes = { submit = false }` types the line without pressing Enter.
Sent notes stay in the list with a dim sign. `:RevaiNote clear` removes them.
Notes are saved in `.revai/review/notes.json`, and `.revai/` is added to `.git/info/exclude` once.

**Story walk.** `<leader>vw` starts the walk on the newest `.revai/notes/*.json` (`:RevaiStory start a3f9` picks one).
The reason of the current step shows above its first line, in the real file. `<leader>vj` and `<leader>vk` go to the next and the previous step.
`<leader>vr` marks the step reviewed and goes on. The reviewed steps and the step you are on are saved in `.revai/review/story-<id>.json`, so the next `<leader>vw` (even after closing Neovim) continues at the step you left, with the reviewed steps still checked. With no saved position it starts at the first step not reviewed yet, or at step 1 when all are reviewed. To start over, go to step 1 in the story map panel.
`require("revai.story").status()` and `vim.g.revai_story_status` hold text like `7 of 19` for your status line.
Steps only have line numbers, so a file edited after the notes were written can show a step on the wrong line.

**Story map.** The walk opens a side panel with the story as a tree, like `m` in the viewer. It sits under your file browser (neo-tree), or is a narrow split on the left when there is none. The cursor stays in your code.
`▶` is the step you are on, `✓` a step you marked reviewed, `▶✓` the step you are on when it is reviewed too, `○` the others. Each step shows the reason for the link into it, its lines, and its text. The panel follows `<leader>vj`, `<leader>vk` and `<leader>vr` live.
In the panel, `j` and `k` move between steps, Enter goes to that step's code, `q` closes it. `<leader>vm` shows or hides it. `setup({ story = { panel = false } })` keeps it closed until you ask.
`<leader>vM` (or `:RevaiStory graph`) opens the whole story in a float: boxes joined by lines when they fit, else the tree. `<leader>vt` (or `:RevaiStory tree`) opens the same float as a tree. In the float, `t` switches between the graph and the tree (it says so when the graph does not fit). The same keys work there, and Enter closes the float and goes to the step.
File names are never cut with `...`. A name that is too long for its line goes on over the next lines, after a slash.
The map reads `links` from the notes, as the viewer does: `{ "from": 1, "to": 2, "why": "..." }`, step numbers counted from 1. No `links` key gives a chain in story order. If some steps of the notes were skipped as bad, the links are not used, because the numbers would no longer match.

**Voice.** `<leader>vv` starts recording, and stops it when pressed again. In a note box press `<C-v>`.
The text goes into the note box at the cursor, or opens a new note box on the current line.
It records with `pw-record` (or `arecord`) and turns the speech into text with `whisper-cli` (whisper.cpp) and a model file, all offline.
Both are settings: `voice = { recorder = {...}, transcriber = {...}, model = ..., language = "en" }` with `{wav}`, `{model}` and `{lang}` inside the arguments.
`:RevaiVoice check` says what is missing and where to get it. The plugin never installs or downloads anything.

## Limits

- Notes are only as honest as the agent that wrote them.
  A block with no note shows no card. Nothing is guessed.
- Notes go stale when code changes after they were written.
- A wrong pairing could mark the wrong words. Press `d` for the
  classic view.
- New (untracked) files over 2 MB are shown as binary, not read.
- A terminal cannot match a web page pixel for pixel.

## Tested on

| | Version |
|---|---|
| System | Linux (Fedora 45), x86_64 |
| Rust | 1.90 and 1.99 |
| Neovim | 0.12.1 |
| tmux | 3.8 |

macOS and Windows are not tested. Review mode needs Neovim 0.11, but
only 0.12.1 has been tried.

## Contributing and license

Bug reports and pull requests are welcome. Read
[CONTRIBUTING.md](CONTRIBUTING.md) first. To report a security problem,
see [SECURITY.md](SECURITY.md). Changes are listed in
[CHANGELOG.md](CHANGELOG.md).

revai is under the [MIT license](LICENSE).
