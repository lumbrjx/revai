---
name: revai
description: Write review notes for a code change, or a walk through code that is already there, so the owner can read it in revai. Use when the owner asks for review notes or says /revai, after you changed code, when they name a commit or range, or when they want to be shown how some code works.
argument-hint: "[nvim|cli] [review|show] [commit, or what to show]"
---

# revai

You write a notes file. The `revai` viewer shows it next to the diff.
The viewer makes no AI calls. Every reason in it comes from you.

## What the owner can type

`/revai [nvim|cli] [review|show] [more]`

- `/revai cli`: read it in the terminal viewer.
- `/revai nvim`: read it in NeoVim.
- `/revai` with no word for the place: you pick it (step 6).
- `review` (the default): notes on a change. A commit or a range can follow,
  like `/revai nvim review HEAD~1` or just `/revai nvim HEAD~1`.
- `show`: a walk through code that is already there. What to show follows,
  like `/revai nvim show the upload logic` or
  `/revai cli show buf_copy`. With nothing after it, ask what to show,
  in one short question.

`nvim` and `cli` only pick where to open. They do not change the notes.
For `show`, follow **Show** below in place of **Steps**.

## Show

The owner wants to read code. Nothing is reviewed.

1. Find the code. The owner may give a name, or only what it does. Search,
   then read it. Never write a step for lines you have not read.
2. Start at the parent: the function that holds or drives the logic. Then
   follow the order the code runs in, into the helpers that matter.
3. Make the ID, write the file and set the exclude line, as in steps 3 to 5
   of **Steps**, with:
   - `"source": {"kind":"worktree"}`
   - `"blocks": []`
   - `"story"`: 1 to 15 steps over the lines as they are now. Steps do not
     overlap. `"why"` says why we look here now. `"what"` says what these
     lines do.
   - `"title"`, `"why"`, `"words"` and `"links"`: as in **Format**.

   The rules about changed lines and the diff are for `review` only.
4. Open it (step 6).

## Steps

1. Pick the diff.
   - Default: the uncommitted changes (`worktree`).
   - If the owner names a commit or a range, use that.
   - If they only want the staged changes, use `staged`.
2. Read the diff:
   - `worktree`: run `git diff HEAD`, then run
     `git ls-files --others --exclude-standard` and read each new file
     too. The viewer shows new files, so they need notes as well.
   - `staged`: run `git diff --cached`.
   - `commit`: run `git show <rev>`.
   - `range`: run `git diff <from> <to>`.
3. Pick a fresh ID: 4 random lowercase hex characters, for example `a3f9`.
   Check that `.revai/notes/<id>.json` does not exist yet.
   Pick again if it does. Never use `ls` as an ID.
4. Write `.revai/notes/<id>.json` in the repo root (see the format below).
   Create the folder if needed.
5. Make sure notes are never committed.
   Find the exclude file with `git rev-parse --git-path info/exclude`
   (usually `.git/info/exclude`; it differs in linked worktrees).
   If it has no line `.revai/`, add it.
6. Open the viewer for the owner. The word they typed picks the place.
   `<id>` is the notes ID. The repo root is `git rev-parse --show-toplevel`.

   **`/revai cli`**: the terminal viewer. Never open it in NeoVim.
   - If the `TMUX` environment variable is set, use **tmux** (below).
   - Else, or if tmux fails, say in one line:
     `ID <id>. Run: revai <id> --play`

   **`/revai nvim`**: NeoVim. Never open a tmux window.
   - If you **find NeoVim** (below), use **this NeoVim**.
   - Else, or if it fails, say in one line:
     `ID <id>. In NeoVim, run: :Revai <id> --play`
     For `show`: `ID <id>. In NeoVim, run: :RevaiStory start <id>`

   **`/revai` with no word for the place**:
   - If you **find NeoVim**, use **this NeoVim**. If it fails, go on to the
     next bullet.
   - If `TMUX` is set, use **tmux**.
   - If neither works, say in one line:
     `ID <id>. Run: revai <id> --play` (in NeoVim: `:Revai <id>`, or
     `:RevaiStory start <id>` for `show`).

   **Find NeoVim.** The address is `CLAUDE_GUIDE_NVIM`, else `NVIM`. When
   both are empty and `TMUX` is set, you may still be inside a NeoVim
   terminal whose address tmux did not pass on (Sidekick does this). This
   prints the address then, and nothing otherwise:
   `c=$(tmux list-clients -t "$(tmux display-message -p '#{session_id}')" -F '#{client_pid}' | head -1); p=$(ps -o ppid= -p "$c" | tr -d ' '); [ "$(ps -o comm= -p "$p")" = nvim ] && echo "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/nvim.$p.0"`

   **This NeoVim.** With the address in `a`, run one command.
   For `review`:
   `[ "$(nvim --server "$a" --remote-expr 'exists(":Revai")')" = 2 ] && nvim --server "$a" --remote-send '<C-\><C-N>:Revai <id> --play<CR>'`
   For `show`, the walk runs in the real files:
   `[ "$(nvim --server "$a" --remote-expr 'exists(":RevaiStory")')" = 2 ] && nvim --server "$a" --remote-send '<C-\><C-N>:RevaiStory start <id><CR>'`
   (The first keys leave terminal mode, so the command is not typed into
   this chat.) For `show`, check that it started:
   `nvim --server "$a" --remote-expr 'get(g:, "revai_story_status", "none")'`
   prints `1 of N`. If it prints `none`, the walk did not find the notes: it
   looks in the repo of the open file, else of NeoVim's folder. Tell the
   owner to open a file of this repo and run `:RevaiStory start <id>`.
   If it succeeds, say in one line: `ID <id>. Opened in NeoVim.` If the
   command fails, that NeoVim has no such command.

   **tmux.** Run this from the repo root:
   `tmux new-window -n revai -c "<root>" sh -c 'revai "$1" --play || { echo "revai failed. Press enter."; read -r _; }' sh <id>`
   (use this exact form: tmux runs `sh` directly, so it does not depend on
   the owner's login shell, and the window stays open on an error)
   Then say in one line: `ID <id>. Opened in a new tmux window.`

## Format

See `example.json` next to this file. Fields:

- `"id"`: the ID. The file name is `<id>.json`.
- `"created"`: the time now, like `2026-12-14T10:40:00Z`.
- `"title"`: 2 to 5 words.
- `"source"`: one of these four, and nothing else:
  `{"kind":"worktree"}`, `{"kind":"staged"}`,
  `{"kind":"commit","rev":"<rev>"}`,
  `{"kind":"range","from":"<rev>","to":"<rev>"}`.
  A rev never starts with `-` and never contains `..`.
- `"why"`: one or two plain sentences on the whole change.
- `"blocks"`: one entry per diff block you can explain:
  - `"file"`: path relative to the repo root. No `..`.
  - `"line"`: a line number in the NEW file, inside the block.
  - `"anchor"`: the exact text of that line. The viewer uses it to
    notice when the code has moved since you wrote the note.
  - `"reason"`: why the change was made.
  - `"what"` (optional): one short sentence on what the change does.
  - `"see"` (optional): a list of related places, each `"file:line"`.
- `"words"`: a list of the hard words you used. Each one is an object
  with `"word"` and a one-line `"meaning"`, like
  `[{"word":"overflow","meaning":"writing past the end of a buffer"}]`.
  It is a list of objects, not an object of word to meaning.
- `"story"`: the change told in order, for Play (`p` in the viewer).
  A list of steps, each:
  - `"file"`: path relative to the repo root. No `..`.
  - `"lines"`: `[first, last]` line numbers in the NEW file, inclusive.
    For a change that only deletes lines, give the lines around it.
  - `"why"`: why we go to this file now, tied to the step before.
    Example: "The parser now needs the old text, so we add a way to
    read it here."
  - `"what"` (optional): one short sentence on what this step changes.
- `"links"` (optional): which step affects which, for the story map
  (`m` in the viewer). A list of links, each:
  - `"from"` and `"to"`: step numbers, count from 1, the same numbers
    the Play card shows. The link means: step `from` affects step `to`.
  - `"why"`: a short plain reason, for example "upload.c calls the
    function that step 1 changes".

## The story

The viewer plays the steps one by one. For each step it shows the file,
the lines and your `"why"`, then types the change in front of the owner.

- Start from the change everything else depends on. Then follow the
  links: what does the next change need from this one?
- A step can cover part of a block. Come back to the same file in a
  later step when a later change needs it there.
- Cover every changed line exactly once. Steps must not overlap.
- 3 to 15 steps. Merge tiny steps; split a step that does two things.
- The order is your explanation, not a recording of the edits. Never
  claim "first I did X" unless you know it.

## The links

After the story, write the links: one for each real dependency between
two steps. The viewer draws them as a map, so the owner sees which step
affects which.

- Write a link when a later step needs something from an earlier one: it
  calls it, reads it, or would break without it.
- Write no link for steps that only follow each other. If you leave
  `"links"` out, the viewer shows the steps in story order by itself. If
  the steps really are independent, write `"links": []`: the map then
  draws no lines.
- A link points forward: `from` is a lower number than `to`. Never link a
  step to itself.
- Keep every `"why"` to one short plain sentence. The same rules apply as
  for the story: only what you know, no dashes, no jargon.
- No links is fine. Do not invent one to fill the map.

## Rules

- Only write a reason you know. Never guess.
  If you cannot tell why a block changed, ask the owner first, in one
  short question per block, before you write the file. Use their answer.
  If they do not know or do not answer, leave that block out.
  A block with no note is fine. A wrong reason is not.
- Never guess units, meanings or intent the code does not show.
  Write `20000`, not `20000 ms`, unless the code or the owner says ms.
- Never write in `"why"` that the reason is unknown. Say what changed,
  plainly. The viewer already marks blocks that have no note.
- Never invent a block that is not in the diff.
- Keep `reason` and `what` short and plain. No jargon without a `words` entry.
- Do not use em dashes or en dashes.
- Do not put secrets, tokens or private data in the notes.
- Write only inside `.revai/` and the exclude file (`info/exclude`). Do not change code.
