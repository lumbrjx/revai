# Changelog

## Unreleased

- `/revai show`: a walk through code that did not change, in the terminal
  viewer and in Neovim.
- The Neovim story walk no longer opens code over a terminal or a side
  panel.
- The skill finds Neovim when tmux does not pass its address on.

## 0.1.0 (2026-12-30)

The first release.

### Terminal viewer

- Diff with the changed words marked and the reason beside each block.
- Before and after views of a block, and a classic two line view.
- Syntax colors in C, C++, Go, Java, JavaScript, TypeScript, Python,
  Rust, Lua, TOML, JSON and Bash.
- Play: the change told as a story, typed in step by step.
- Story map: which step affects which, as boxes or as a tree.
- Click or hover a name to read its definition and where it is used.
- Mouse support and a config file.

### Neovim plugin

- Review mode in your real files: diff, after and before views.
- Walk changed blocks across every repo under one folder.
- Notes back to your agent, sent through tmux.
- Story walk with a map panel.
- Voice notes, transcribed on your machine.

### Skill

- `/revai`, `/revai cli` and `/revai nvim`.
