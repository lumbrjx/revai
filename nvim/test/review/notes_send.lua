local H = require("helper")
vim.g.mapleader = " "
local store = require("revai.notes.store")
local export = require("revai.notes.export")
local send = require("revai.notes.send")
local notes = require("revai.notes")
local signs = require("revai.notes.signs")
require("revai.review.colors").setup()

local msgs = {}
vim.notify = function(msg)
  msgs[#msgs + 1] = msg
end
local function said(text)
  for _, m in ipairs(msgs) do
    if m:find(text, 1, true) then
      return true
    end
  end
  return false
end

-- ===== export =====
local a = { id = "n1", file = "src/buf.c", line = 40, end_line = 42, code = { "a", "b", "c" }, text = "fix it" }
local b = { id = "n2", file = "notes.zzz", line = 7, end_line = 7, code = { "tick ``` here" }, text = "second note" }
local expected = table.concat({
  "# Review notes",
  "",
  "Please fix each note below. Each note has the file and line, the code, and what I want.",
  "",
  "## 1. src/buf.c:40-42",
  "",
  "```c",
  "a",
  "b",
  "c",
  "```",
  "",
  "fix it",
  "",
  "## 2. notes.zzz:7",
  "",
  "````",
  "tick ``` here",
  "````",
  "",
  "second note",
  "",
}, "\n")
H.check("markdown: exact text, the fence grows around backticks", export.markdown({ a, b }) == expected, export.markdown({ a, b }))
local u = export.markdown({ { id = "n3", file = "x.c", line = 1, end_line = 1, code = { "int é;" }, text = "héllo ✓ 100% `q` \"quoted\"\nline two" } })
H.check("markdown keeps unicode, percent, quotes and newlines", u:find("héllo ✓ 100% `q` \"quoted\"\nline two", 1, true) ~= nil and u:find("int é;", 1, true) ~= nil, u)

local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end
local repo = vim.fn.tempname()
vim.fn.mkdir(repo, "p")
sh(repo, "init", "-q")
local root = store.root(repo)
local path = export.write(root, { a })
H.check("write returns the path of review.md", path == root .. "/.revai/review.md" and vim.fn.filereadable(path) == 1, path)
H.check("write leaves no tmp file", vim.uv.fs_stat(path .. ".tmp") == nil)
H.check("the file holds the markdown", table.concat(vim.fn.readfile(path), "\n") .. "\n" == export.markdown({ a }))

-- ===== send.line =====
local line = send.line(path)
H.check("the line has no newline and the path after @", not line:find("\n", 1, true) and line:find("@" .. path, 1, true) ~= nil, line)

-- ===== deliver, with fake tmux and wl-copy first on the PATH =====
local bin = vim.fn.tempname()
vim.fn.mkdir(bin, "p")
local function script(name, body)
  local lines = { "#!/bin/sh" }
  vim.list_extend(lines, vim.split(body, "\n", { plain = true }))
  vim.fn.writefile(lines, bin .. "/" .. name)
  vim.fn.setfperm(bin .. "/" .. name, "rwxr-xr-x")
end
script(
  "tmux",
  [[for a in "$@"; do printf '[%s]' "$a"; done >> "$FAKE_LOG"; printf '\n' >> "$FAKE_LOG"
case "$1" in
  list-panes) printf '%b' "$FAKE_WINDOWS" ;;
  display) case "$*" in *window_id*) echo "$FAKE_OWN_WINDOW" ;; *) echo main ;; esac ;;
esac
exit 0]]
)
script(
  "wl-copy",
  [[if [ -n "$FAKE_CLIP_FAIL" ]; then exit 1; fi
while IFS= read -r l || [ -n "$l" ]; do printf '%s\n' "$l"; done > "$FAKE_CLIP"
exit 0]]
)
local real_path = vim.env.PATH
vim.env.TMUX_PANE = nil -- the tests must not depend on the tmux pane they run in
vim.env.PATH = bin .. ":" .. real_path
local log, clip = vim.fn.tempname(), vim.fn.tempname()
vim.env.FAKE_LOG, vim.env.FAKE_CLIP = log, clip
vim.env.TMUX = "fake"

local function log_lines()
  return vim.fn.filereadable(log) == 1 and vim.fn.readfile(log) or {}
end
local function deliver(l, opts)
  local res
  send.deliver(l, opts or {}, function(r)
    res = r
  end)
  return res
end

vim.env.FAKE_WINDOWS = "@1\\tzsh\\t1\\t0\\t\\t\\n@3\\tclaude\\t1\\t0\\t\\t\\n"
local r = deliver("Please fix it")
local ll = log_lines()
H.check("one claude window: sent", r and r.ok and r.how == "tmux", r)
H.check("the line is typed literally, then Enter", vim.tbl_contains(ll, "[send-keys][-t][@3][-l][--][Please fix it]") and vim.tbl_contains(ll, "[send-keys][-t][@3][Enter]"), ll)

vim.fn.delete(log)
deliver("again", { submit = false })
ll = log_lines()
H.check("submit = false types the line and does not press Enter", vim.tbl_contains(ll, "[send-keys][-t][@3][-l][--][again]") and not vim.tbl_contains(ll, "[send-keys][-t][@3][Enter]"), ll)

vim.fn.delete(log)
deliver("a b; c $(x) 'q'")
H.check("a line with spaces and shell characters stays one argument", vim.tbl_contains(log_lines(), "[send-keys][-t][@3][-l][--][a b; c $(x) 'q']"), log_lines())

vim.env.FAKE_WINDOWS = "@3\\tclaude\\t1\\t0\\t\\t\\n@5\\tclaude-2\\t1\\t0\\t\\t\\n"
local selects = 0
local real_select = vim.ui.select
vim.ui.select = function(items, _, on_choice)
  selects = selects + 1
  on_choice(items[2])
end
vim.fn.delete(log)
r = deliver("pick")
H.check("two windows: the owner picks the second", r and r.ok and vim.tbl_contains(log_lines(), "[send-keys][-t][@5][-l][--][pick]"), { r, log_lines() })
deliver("again")
H.check("the choice is remembered for the session", selects == 1, selects)
vim.ui.select = real_select

vim.env.FAKE_WINDOWS = "@1\\tzsh\\t1\\t0\\t\\t\\n"
vim.fn.delete(log)
r = deliver("to the clipboard")
H.check("no claude window: the clipboard is used", r and r.ok and r.how == "clipboard" and vim.fn.readfile(clip)[1] == "to the clipboard", { r, vim.fn.filereadable(clip) == 1 and vim.fn.readfile(clip) })
H.check("no send-keys call was made", not vim.tbl_contains(vim.tbl_map(function(l) return l:find("send-keys", 1, true) ~= nil end, log_lines()), true), log_lines())

vim.env.TMUX = nil
vim.fn.delete(clip)
r = deliver("outside tmux")
H.check("outside tmux: the clipboard", r and r.how == "clipboard" and vim.fn.readfile(clip)[1] == "outside tmux", r)
vim.env.TMUX = "fake"

vim.env.FAKE_CLIP_FAIL = "1"
r = deliver("nothing works")
H.check("when nothing works: ok is false", r and r.ok == false and r.how == "none", r)
vim.env.FAKE_CLIP_FAIL = nil

-- ===== notes.send, the whole path =====
vim.fn.writefile({ "l1", "l2", "l3" }, repo .. "/a.c")
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.c"))
local buf = vim.api.nvim_get_current_buf()
local s = notes.store(buf)
store.add(s, { file = "a.c", line = 1, end_line = 1, code = { "l1" }, text = "SECRET-NOTE-TEXT one" })
store.add(s, { file = "a.c", line = 3, end_line = 3, code = { "l3" }, text = "SECRET-NOTE-TEXT two" })
notes.refresh(s)
vim.env.FAKE_WINDOWS = "@3\\tclaude\\t1\\t0\\t\\t\\n"
vim.fn.delete(log)
msgs = {}
notes.send()
ll = log_lines()
local typed
for _, l in ipairs(ll) do
  if l:find("[-l]", 1, true) then
    typed = l
  end
end
H.check("send: the fixed line is typed with the path of review.md", typed and typed:find("Please fix the review notes in @" .. root .. "/.revai/review.md", 1, true) ~= nil, ll)
H.check("send: the note text never goes through tmux", not table.concat(ll, "\n"):find("SECRET", 1, true), ll)
H.check("send: review.md holds both notes", table.concat(vim.fn.readfile(root .. "/.revai/review.md"), "\n"):find("SECRET-NOTE-TEXT two", 1, true) ~= nil)
local sent = 0
for _, n in ipairs(store.open(root).notes) do
  if n.sent_at then
    sent = sent + 1
  end
end
H.check("send: both notes are marked sent", sent == 2, sent)
local marks = vim.api.nvim_buf_get_extmarks(buf, signs.ns, 0, -1, { details = true })
H.check("send: the signs show sent", #marks == 2 and marks[1][4].sign_hl_group == "RevaiNoteSent", marks)
H.check("send: tells how many were sent", said("sent 2 notes"), msgs)
msgs = {}
notes.send()
H.check("a second send says there is nothing to send", said("no notes to send"), msgs)

-- a failing delivery marks nothing as sent
store.add(s, { file = "a.c", line = 2, end_line = 2, code = { "l2" }, text = "third" })
vim.env.FAKE_WINDOWS = "@1\\tzsh\\t1\\t0\\t\\t\\n"
vim.env.FAKE_CLIP_FAIL = "1"
msgs = {}
notes.send()
H.check("a failed delivery keeps the notes unsent and says why", #store.pending(s) == 1 and #msgs >= 1, { store.pending(s), msgs })
vim.env.FAKE_CLIP_FAIL = nil

-- ===== final review fix: never type into Neovim's own tmux window =====
vim.env.PATH = bin .. ":" .. real_path
vim.env.TMUX = "fake"
vim.env.TMUX_PANE = "%9"
vim.env.FAKE_OWN_WINDOW = "@3"
vim.env.FAKE_CLIP_FAIL = nil
vim.env.FAKE_WINDOWS = "@3\\tclaude-nvim\\t1\\t0\\t\\t\\n@5\\tclaude\\t1\\t0\\t\\t\\n"
vim.fn.delete(log)
r = deliver("not into nvim")
ll = log_lines()
H.check("own window is skipped: the line goes to the other claude window", r and r.ok and vim.tbl_contains(ll, "[send-keys][-t][@5][-l][--][not into nvim]") and not vim.tbl_contains(ll, "[send-keys][-t][@3][-l][--][not into nvim]"), ll)
vim.env.FAKE_WINDOWS = "@3\\tclaude-nvim\\t1\\t0\\t\\t\\n"
vim.fn.delete(log)
vim.fn.delete(clip)
r = deliver("only self")
H.check("only the own window matches: nothing is typed, the clipboard is used", r and r.how == "clipboard" and not table.concat(log_lines(), "\n"):find("send-keys", 1, true), { r, log_lines() })
vim.env.TMUX_PANE = nil
vim.env.PATH = real_path

-- ===== session names in the picker =====
vim.env.PATH = bin .. ":" .. real_path
vim.env.TMUX = "fake"
vim.env.TMUX_PANE = nil
vim.env.FAKE_CLIP_FAIL = nil
local function pane(id, name, active, index, title, path)
  return table.concat({ id, name, active, index, title, path }, "\\t") .. "\\n"
end
local function reset_choice()
  send.forget()
end

reset_choice()
vim.env.FAKE_WINDOWS = pane("@2", "claude", "1", "2", "✳ Interactive Claude Code Neovim plugin", "/home/u/code")
  .. pane("@3", "claude", "1", "3", "⠐ Pull latest changes", "/home/u/code/revai")
  .. pane("@4", "claude", "1", "4", "", "/home/u/code/api-server")
  .. pane("@17", "nvim", "1", "5", "devbox", "/home/u/code/guide.nvim")
local labels
vim.ui.select = function(items, o, on_choice)
  labels = vim.tbl_map(o.format_item, items)
  on_choice(items[1])
end
vim.fn.delete(log)
r = deliver("which one")
H.check("the picker lists only the claude windows", labels and #labels == 3, labels)
H.check("the picker shows number, name, session name and folder", labels and labels[1]:find("2", 1, true) and labels[1]:find("claude", 1, true) and labels[1]:find("Interactive Claude Code Neovim plugin", 1, true) and labels[1]:find("(code)", 1, true), labels)
H.check("the picker leaves out the title glyph", labels and not labels[1]:find("✳", 1, true) and labels[2]:find("Pull latest changes", 1, true) and not labels[2]:find("⠐", 1, true), labels)
H.check("a window with no title says so", labels and labels[3]:find("no title", 1, true) and labels[3]:find("api-server", 1, true), labels)
H.check("the result names the session that got the notes", r and r.ok and r.detail:find("Interactive Claude Code Neovim plugin", 1, true) ~= nil, r)
H.check("the line went to the picked window", vim.tbl_contains(log_lines(), "[send-keys][-t][@2][-l][--][which one]"), log_lines())

-- the choice is kept, and can be changed
labels = nil
vim.fn.delete(log)
deliver("again")
H.check("the kept choice is used without asking", labels == nil and vim.tbl_contains(log_lines(), "[send-keys][-t][@2][-l][--][again]"), { labels, log_lines() })
send.forget()
vim.ui.select = function(items, o, on_choice)
  on_choice(items[2])
end
local picked
send.pick({}, function(c)
  picked = c
end)
H.check("pick asks again and returns the window", picked and picked.id == "@3" and picked.title == "Pull latest changes", picked)
vim.fn.delete(log)
deliver("after the new pick")
H.check("after a new pick the notes go to the new window", vim.tbl_contains(log_lines(), "[send-keys][-t][@3][-l][--][after the new pick]"), log_lines())

-- only the active pane of a window counts
send.forget()
vim.env.FAKE_WINDOWS = pane("@6", "claude", "0", "6", "✳ the other pane", "/home/u/a") .. pane("@6", "claude", "1", "6", "✳ the active pane", "/home/u/b")
labels = nil
vim.ui.select = function(items, o, on_choice)
  labels = vim.tbl_map(o.format_item, items)
  on_choice(items[1])
end
send.pick({}, function() end)
H.check("only the active pane of a window is listed", labels and #labels == 1 and labels[1]:find("the active pane", 1, true) and not labels[1]:find("other pane", 1, true), labels)

-- the picker is not used when there is no window
send.forget()
vim.env.FAKE_WINDOWS = pane("@1", "zsh", "1", "1", "x", "/home/u")
picked = "unset"
send.pick({}, function(c)
  picked = c
end)
H.check("pick with no claude window gives nil", picked == nil, picked)

vim.ui.select = real_select
vim.env.PATH = real_path
