# Decisions

## Story map

Why: Play shows a change one step after the other, and the owner could not see how the steps
connect. The map shows which step affects which.

- The links come from the agent, in the notes (`links`), with a short reason each. revai
  makes no AI calls and never guesses a link. The owner chose this over names found by revai.
- Notes with no `links` key get a chain in story order, each link carrying the `why` of the step
  it points to, and the map title says "story order". A list of links, even an empty or an
  unusable one, is the agent's word: the map draws exactly those links, because a chain would
  claim links the agent did not write. The agent's links apply only to the agent's own story.
- A link that is malformed is skipped when the notes are read, so one typo never stops the
  notes from opening. Links to a missing step, to the same step, and repeated links are
  cleaned when the view is built. A link that would close a cycle is dropped by the map, in
  step order.
- The map is a popup over the diff (`m`), like the words popup. A panel beside the code during
  Play was left for later, since it changes the wide layout where the note cards sit.
- The layout rules: links are drawn in
  groups, lines of different groups never join, a crossing keeps the vertical line whole, and
  the graph is not drawn when it would be wrong, too wide or too tall: the tree is shown.
- The tree stops moving right once a step would leave fewer than 24 columns for text, so a long
  chain stays readable.
- Play without typing needs no code: `[ui] animate = false`.

Left for later:
- A map that stays on screen beside the code during Play.
- Mouse support in the map (click a box to play from there).
- Opening the real file in Neovim at a line, marking blocks OK or needs fix, a progress counter.

### Story map review

A fresh reviewer ran about 79,000 random plans through the graph and the viewer and found no false
arrow, no line through a box and no panic. It found two important problems. Both are fixed, each
with a test written first.

- The cursor was invisible on a graph box that is not the leftmost in its row of boxes, and a
  box beside the cursor looked selected. Each map now has regions (the cells of every box, the
  whole line of a tree node), and the cursor marks only those cells.
- A chain of arrows that the agent never wrote was drawn when the notes had `"links": []`, and
  the agent's step numbers were applied to revai's own one-step-per-block story when the notes
  had links but no story. Now a list of links is used as given, only with the agent's story, and
  a chain made up by revai is named "story order" in the map title.

Rulings:
- The tree still stops moving right past a depth. Children then print at the parent's column.
- A very long reason beside an arrow runs up to the next arrowhead.

Left for later (minor):
- Past the depth cap in the tree, children of the last step look like siblings. The reason line
  does not name the parent step.
- Emoji with variation selectors or joiners, and combining accents, are measured differently by
  the box drawing and by the text width, so a box border can move by a column.
- A reason beside an arrow can end right against the next box's arrowhead.
- The map is built on every frame, and the cost grows with the square of the steps (500 steps
  take 20 ms, 5,000 take 450 ms). It only matters for diffs with very many hunks and no notes.
- In the tree, the colour of the current step covers the whole branch prefix of its lines, so
  the bars of unrelated ancestor branches turn cyan too.

### Story map: rulings from the build

- Links are read leniently: a link that does not parse is skipped, and a `links` value that is not a list counts as no list. A list of links is the agent's word, even when it is empty or unusable.
- A tree node shows the path in its header, then the reason lines (`↳`), then `line 3` or `lines 3 to 9`, then the text. A step with no text leaves the text out.
- Cycles are broken as in the Lua version: links are taken in (from, to) order and a link is dropped when its target already reaches its source. Without that rule a cycle overflows the stack.
- The glyph width check of the Lua version is left out: in Rust the width comes from `unicode_width`, which counts these glyphs as one column, so the picture and its measure agree.
- The reason list under the graph skips links that have no reason. `hang()` is shared by the tree and the graph.
- A step's text in the map is its `what`, else its `why`.
- `q` quits from inside the map, `m` closes it, and the mouse (the wheel too) is ignored while it is open.
- The popup keeps the first line and the footer and uses the full width.
- Tabs in a reason are not handled by `storymap` itself (the viewer cannot reach them, `notes::sanitize` turns tabs into spaces). A 10,000 step chain overflows the stack in a debug build only.

### Review mode in NeoVim: rulings from the build

- The diff is computed in Lua from `git show HEAD:<file>` and `vim.diff`, not taken from gitsigns. Gitsigns compares with the index (staged text), review mode with `HEAD`, so a staged change can show review colours without a gitsigns sign.
- Blocks come in five kinds: `added`, `removed`, `format` (same words once spaces and line breaks are ignored), `edit` (at least half of the words are shared) and `replace`. The word diff stops at 250,000 word pairs and the block becomes `replace`.
- The old rows are drawn by the plugin as virtual lines, so the block bar can run through them. Their code colours come from Tree-sitter on the `HEAD` text, and are plain when there is no parser.
- The before view hides the new rows with `conceal_lines`. Rows hung on a hidden row would vanish too, so the old rows hang on the next visible row (or below the previous one at the end of the file). The buffer is read only in this view, and its old `modifiable` value is put back.
- A block that has only removed lines (after view) or only added lines (before view) shows one grey marker row, such as `3 lines removed`, so it is not invisible.
- The bar is drawn by a custom `statuscolumn`. It replaces the window's own `statuscolumn`, `signcolumn` and `relativenumber` while review mode is on and restores them after. A `statuscolumn` set by another plugin is not combined with it.
- Review mode opens the neo-tree git status list (as the old `<leader>gm` did) when neo-tree is installed. `tree = false` turns that off.
- A file that is not in a git repo gets one message, `revai review: not in a git repo`, and no marks.
- Not done on purpose: comparing with another commit or branch, following renamed files, and the story map and Play mode (those stay in the Rust viewer).

### Notes, story walk and voice in NeoVim: rulings from the build

- Sending to Claude uses tmux `send-keys -l` with one fixed line. The note text goes into `.revai/review.md`, never through the keys, so quotes, newlines and length cannot break the message. One window whose name contains the target is used without asking. Several: the owner picks once per session. None: `wl-copy`.
- Only `wl-copy` is used for the clipboard. Without a clipboard provider Neovim's `+` register is a plain register and proves nothing, so there is no `setreg` fallback.
- Notes live in `<repo>/.revai/review/notes.json`, written through a temp file and a rename. A broken file is kept as `notes.json.bad-<time>` and the owner is told once. A file with some broken notes keeps the good ones and a copy of the original.
- A note finds its line again by its code (nearest match within 200 lines, the earlier line on a tie). Not found: a red `?` sign on the stored line, and the stored line is not changed.
- The story is read only. A step needs a file, two whole line numbers (swapped if reversed) and a reason. Other steps are skipped and counted. A step file outside the repo is not opened. Story ids may only contain letters, digits, `_` and `-`.
- The story walk shows one step at a time. Steps have no anchor text, so a file edited after the notes were written can show a step on the wrong line.
- Voice tools are command lists in the settings. The recorder gets SIGINT so the wav is finished, the wav lives in a private (0700) temp folder and is always deleted, and closing the note box while recording drops the recording.
- The plugin never installs or downloads a speech tool. `:RevaiVoice check` only reports.
- Tests use fake `tmux`, `wl-copy`, recorder and transcriber scripts first on the `PATH`. No test uses a microphone, the network, the real clipboard or the owner's tmux server.
- The picker for the Claude window shows the window number, its name, the session name and the folder. Claude Code puts the session name (the name you gave it with a rename, or its own summary) in the tmux pane title, behind a star or a spinner glyph, so the plugin reads `#{pane_title}` of the active pane of each window and removes that glyph. Only windows of the current tmux session are listed. `:RevaiNote target` forgets the kept choice and asks again.
- Old rows get their code colours from Tree-sitter on the `HEAD` text. A language with no parser borrows the parser of a close relative: C++ (and Objective-C, CUDA) use the C parser when their own parser is not installed. The owner's Neovim only has the C parser, and `.h` files are C++ for Neovim, so before this the old rows of every header were plain. The real rows get their colours from the old regex syntax and clangd, which the old text cannot have, so the colours are close but not identical.

### Review against another base: rulings from the build

- One base for the whole Neovim session, not one per file or per repo. It is set with `:RevaiReview base <name>` and read again on every write and focus, so the fork point follows `main` and your branch.
- A name means the merge base of that name and `HEAD`, as a pull request shows it. The tip of `main` would show every later commit on `main` as a change in reverse. A name with no shared history with `HEAD` is used as it is.
- The name must be a commit in the repo of the current file, and may not start with `-`. A bad name is refused with a message and the old base stays.
- Another repo that has no such name gets one warning (`not a branch, tag or commit in this repo`) and no blocks, not a silent comparison with `HEAD`. `<leader>j` says the same.
- Switching review mode off puts the base back to `HEAD`, so the next `<leader>gm` starts plain. Setting a base while review mode is off turns it on. A bad name or a reset does not.
- `HEAD` costs no extra git call. Another base costs one `merge-base` call per file load.

### Review scope: rulings from the build

- The walk covers the repo of the folder Neovim was opened in, plus every repo one folder below it (a folder with a `.git`, file or folder). One level only. A file outside that folder walks only its own repo, as before.
- A mute list, not a "review only these" list. Anything not muted always shows, so a repo Claude starts editing cannot stay hidden.
- Folders are muted by their first path component (`docs`, `svc-a`, `t.sh`). The file also accepts deeper paths by hand (`docs/archive`). A name that only starts the same does not match (`doc` does not mute `docs`).
- A muted folder is skipped by `<leader>j` and `<leader>k` only. Opened by hand, it keeps its colours. The neo-tree git status list is not filtered.
- Each repo uses its own base. A repo without the chosen name is skipped with one warning that names it, and the others still walk. If no repo has it: the old message.
- The scope file is `.revai/review/scope.json` in the folder Neovim was opened in, written through a temp file and a rename, git-ignored once. A broken file is kept as `scope.json.bad-<time>` and the owner is told.
- Submodule changes come from the submodule's own repo. The big repo's diff runs with `--ignore-submodules=all`, and a `diff --git` line clears the current file. Before, a changed submodule pointer gave a block in the previous file.
- Untracked folders in a repo (a repo of its own) are not walked as files.

### View of one block: rulings from the build

- `<leader>gb` changes only the block under the cursor: new code, old code, then the file's own view. The whole-file cycle moved to `<leader>gB`. `<leader>gc` opens the scope picker.
- The view sticks to the block, it does not follow the cursor. In the old view the new rows are hidden, so the cursor slides off the block, and a view that followed the cursor would flip back by itself.
- One block has its own view at a time, in one buffer. Turning another block, a whole-file view, typing, or review off puts the first one back. A block that no longer exists after a recompute is dropped.
- The cycle starts from the file's view and ends there: with the file in the `after` view the block goes before, diff, then follows the file again.
- While a block shows the old code the whole buffer is read only, as in the whole-file old view. A block in the `after` view stays editable, and the first edit ends it.
- The status line shows `block <view>` while a block has its own view.
- The first press while review mode is off only turns it on, like the whole-file cycle.

### Story map in NeoVim: rulings from the build

- `story/map/` is a port of `src/storymap/` to Lua, function by function, so the two viewers draw the same picture. The Rust tests are the spec: the Lua tests port them, including the ones that read the drawn picture back and check every arrow against the links, and a run over 150 random plans.
- The map stays pure (lines and colour spans in and out). Drawing lives in `panel.lua`.
- The side panel shows the tree, because the graph needs width. The graph is a float that opens on demand and falls back to the tree when it does not fit.
- The panel is a split under the neo-tree window when one is open at that moment, else a 38 column split on the left. If neo-tree is opened later, it opens beside the panel, not above it.
- The panel opens with the walk and closes with it. `<leader>vm` and `setup({ story = { panel = false } })` override that. Closing the panel by hand does not stop the walk.
- Marks: the current step is `▶`, steps marked reviewed with `<leader>vr` are `✓`. The viewer marks every step before the current one as done. The walk has an explicit reviewed state, so it uses that.
- The panel cursor moves between steps with `j` and `k` without moving the walk. Enter moves the walk, in a code window (the previous window, else the first code window).
- Links come from the notes as in the viewer. No `links` key: a chain with each step's own reason. If any step was skipped as bad, links are dropped, because the step numbers would point at the wrong steps. A bad link is left out, never an error.
- The panel is redrawn on the walk's own events and on `WinResized`. It does not watch edits of the notes file while the walk runs.
- Lua has no integer division operator in LuaJIT, so `//` is written as `math.floor(a / b)`. All the inputs of those divisions are non-negative.
- File names are wrapped, not cut. The viewer cuts a long path on the left (`.../mod.rs`); the Lua map breaks it after a slash and goes on over the next lines (a name with no slash is split by width), in the tree, the panel and the graph. A graph box grows taller for it and only its text is ever cut, never the name. The Rust viewer still cuts, which is a known difference between the two.
- The tree has a float of its own (`<leader>vt`, `:RevaiStory tree`), and `t` in a float switches between the tree and the graph in place, keeping the step under the cursor. `<leader>vM` still opens the graph first and falls back to the tree when the graph does not fit.

### Story walk: remembering the walk between sessions

- The reviewed steps were always saved, but the walk started at step 1 each time, and the current step showed `▶` even when it was reviewed, so a mark on the step you were on looked forgotten.
- The state file `.revai/review/story-<id>.json` now also holds `at`, the step you were on. It is written on every move. A new walk continues there and says so (`continuing at step N of M`).
- No saved position (a file from before): start at the first step not reviewed. All reviewed: step 1. A saved position past the end of the story is ignored.
- A step that is current and reviewed has its own mark, `▶✓`, lit as the current step. The Rust viewer has three marks and is unchanged.
- The position is per notes id. A new notes file (a new id) starts at step 1, as before.
- Restarting from step 1 is done by going to it in the map panel. There is no option to turn resuming off.

### Notes format: forgiving about the shape of words and see

- An agent wrote `"words"` as an object of word to meaning, and the viewer refused the whole file with `invalid type: map, expected a sequence at line 66 column 11`. The skill said "hard words, each with a one-line meaning", which does not say the shape.
- `words` is now read as a list of `{ "word", "meaning" }` or as an object of `"word": "meaning"`, in the order written. A broken entry is left out. Any other type means no words. The same rule as `links`: a note about a word never stops the notes from opening.
- `see` is read as one text or a list of texts. Anything that is not text is left out.
- `blocks` and `story` must still be lists, because there is no honest way to read an object as blocks. The error now names the key: `"blocks" must be a list, found an object`, not a line and a column.
- The skill file says the exact shape of `words` and `see`. Notes already written by the skill are unchanged.
- The installed `revai` binary and the copy of the skill in `~/.claude/skills/revai/` are copies. Both must be updated by hand (`cargo install --path .`, and copying `agent/skills/revai/`).

### Show: a walk through code that did not change

- `show` reuses the notes format: `blocks` is empty and the story steps point at lines as they are. No new field, so both viewers read old and new notes the same way.
- A step with no changed rows now shows its file in the terminal viewer. Before, it showed only the card and "Nothing changed here (the code moved)". The same now happens in a review whose step points at moved code, with the line "Nothing changed on these lines." under the card.
- The file is read by the lookup worker, so that worker now starts with `[ui] mouse = false` too.
- A walk step is not a jump: `esc` leaves Play and closes the file, it does not go back to it.
- The Neovim walk never opens code over a terminal, a side panel or a float.
- The skill finds Neovim through the tmux client when `$NVIM` is empty. This covers an agent in a tmux session that a Neovim terminal shows, as Sidekick does. It takes the first client of the session, so with two viewers of one session it may pick the wrong one.

## Going public

- MIT license: short, and the usual choice for a developer tool.
- The Neovim plugin sits at the repo root (`lua/`, `plugin/`), so a plugin manager needs no
  runtime path line. Its tests stay in `nvim/test/`. Cost: a config that appends `nvim/` to
  the runtime path finds nothing there now and should drop those lines.
- `/revai cli` and `/revai nvim` say where to open the notes. With no word the skill picks, as
  before. `/revai nvim` outside a Neovim terminal prints the command: the skill does not look
  for other running Neovims, because sending keys into an editor can interrupt typing.
- Release programs are static (musl), built in a container. A build on a new Linux needs a new
  glibc and would not start on older systems. Cost: only x86_64 Linux is built.
- The release profile strips symbols and links with LTO: 16.1 MB became 14.1 MB. Optimising for
  size saved 0.8 MB more and was not worth slower highlighting.
- The minimum Rust is 1.90, set by a dependency of tree-sitter.
- Planning notes (`docs/superpowers/`) are kept on the author's machine and not in the repo.
- No CI yet. Tests are run by hand.
