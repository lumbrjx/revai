-- Review scope: the walk goes over every repo under the folder Neovim was opened in,
-- and the owner can mute folders that are not for review.
local H = require("helper")
vim.g.mapleader = " "
vim.cmd("runtime plugin/revai.lua")
local base = require("revai.review.base")
local scope = require("revai.review.scope")
local ui = require("revai.review.scope_ui")
local walk = require("revai.review.walk")

local notes = {}
vim.notify = function(msg)
  notes[#notes + 1] = msg
end

local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
  return vim.trim(r.stdout or "")
end
local function commit(dir, msg)
  sh(dir, "add", "-A")
  sh(dir, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", msg)
end
local function write(path, lines)
  vim.fn.mkdir(vim.fs.dirname(path), "p")
  vim.fn.writefile(lines, path)
end
local function real(p)
  return vim.uv.fs_realpath(p) or p
end
local function repo_with(path, files)
  vim.fn.mkdir(path, "p")
  sh(path, "init", "-q", "-b", "main")
  for name, lines in pairs(files) do
    write(path .. "/" .. name, lines)
  end
  commit(path, "init")
end
local three = { "l1", "l2", "l3" }
local edited = { "l1", "L2", "l3" }

-- The big folder: a root repo, a submodule, two repos of their own, one repo the root does not know,
-- and some plain folders.
local top = real(vim.fn.tempname())
vim.fn.mkdir(top, "p")
local ws = top .. "/ws"
repo_with(top .. "/subsrc", { ["s.c"] = three })
repo_with(ws, { ["docs/d.md"] = three, ["t.sh"] = three, ["README"] = three })
repo_with(ws .. "/svc-a", { ["a.c"] = three })
repo_with(ws .. "/svc-b", { ["b.c"] = three })
repo_with(ws .. "/newrepo", { ["n.c"] = three })
-- svc-a and svc-b are repos inside the root folder that the root repo has not added.
sh(ws, "-c", "protocol.file.allow=always", "submodule", "add", "-q", top .. "/subsrc", "sub")
sh(ws, "add", "docs", "t.sh", "README", ".gitmodules", "sub")
sh(ws, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "root")
-- A new commit inside the submodule: the root repo sees a changed `Subproject commit` line.
sh(ws .. "/sub", "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "inside")
-- Edits
write(ws .. "/docs/d.md", edited)
write(ws .. "/t.sh", edited)
write(ws .. "/docs/new.md", { "new" })
write(ws .. "/loose.md", { "loose" })
write(ws .. "/plain/p.txt", { "plain" })
write(ws .. "/svc-a/a.c", edited)
write(ws .. "/svc-a/u.c", { "u" })
write(ws .. "/svc-b/b.c", edited)
write(ws .. "/newrepo/n.c", edited)
write(ws .. "/sub/s.c", edited)

local old_cwd = vim.fn.getcwd()
vim.cmd("cd " .. vim.fn.fnameescape(ws))
vim.cmd("edit " .. vim.fn.fnameescape(ws .. "/svc-a/a.c"))
local root = scope.root()

local function rel(p)
  return p:sub(#root + 2)
end
local function listed(opts)
  local out = {}
  local list, why, skipped = walk.list(opts)
  for _, b in ipairs(list or {}) do
    out[#out + 1] = rel(b.file) .. ":" .. b.line
  end
  return out, why, skipped
end
local ALL = {
  "docs/d.md:2",
  "docs/new.md:1",
  "loose.md:1",
  "newrepo/n.c:2",
  "plain/p.txt:1",
  "sub/s.c:2",
  "svc-a/a.c:2",
  "svc-a/u.c:1",
  "svc-b/b.c:2",
  "t.sh:2",
}

-- the repos
local repos = scope.repos(root)
local names = vim.tbl_map(function(p)
  return p == root and "." or rel(p)
end, repos)
H.check("repos: the root repo and the repos one folder down, not plain folders", H.same(names, { ".", "newrepo", "sub", "svc-a", "svc-b" }), names)

-- the walk list
local got, why = listed()
H.check("walk: every repo under the folder, untracked files too, no folders, no wrong file for the submodule", H.same(got, ALL), got)
H.check("walk: no second value when all is well", why == nil)

-- mute
H.check("muted: nothing at first", H.same(scope.muted(root), {}))
scope.set_muted(root, "docs", true)
H.check("muted: docs", H.same(scope.muted(root), { "docs" }), scope.muted(root))
got = listed()
H.check("walk: muted folder is skipped", not vim.tbl_contains(got, "docs/d.md:2") and not vim.tbl_contains(got, "docs/new.md:1") and #got == #ALL - 2, got)
got = listed({ all = true })
H.check("walk with all = true: muted folders are still listed", H.same(got, ALL), got)
H.check("is_muted: a file in the folder", scope.is_muted(root, root .. "/docs/d.md") and not scope.is_muted(root, root .. "/loose.md"))
scope.set_muted(root, "doc", true)
H.check("a name that only starts the same does not mute the folder", not scope.is_muted(root, root .. "/docs2/x") and scope.is_muted(root, root .. "/docs/x"))
scope.set_muted(root, "doc", false)
scope.set_muted(root, "docs", true) -- twice does not repeat the entry
H.check("muted: no repeated entry", H.same(scope.muted(root), { "docs" }), scope.muted(root))
scope.set_muted(root, "svc-a", true)
got = listed()
H.check("walk: a muted repo is skipped whole", not vim.tbl_contains(got, "svc-a/a.c:2") and not vim.tbl_contains(got, "svc-a/u.c:1") and vim.tbl_contains(got, "svc-b/b.c:2"), got)
H.check("status variable counts the muted ones", vim.g.revai_review_muted == 2, vim.g.revai_review_muted)

-- the file on disk
local file = root .. "/.revai/review/scope.json"
H.check("saved: the file exists", vim.fn.filereadable(file) == 1)
local excl = vim.fn.readfile(root .. "/.git/info/exclude")
local n_excl = 0
for _, l in ipairs(excl) do
  if l == ".revai/" then
    n_excl = n_excl + 1
  end
end
H.check("saved: .revai/ is git-ignored once", n_excl == 1, excl)
H.check("saved: no temp file left", vim.fn.filereadable(file .. ".tmp") == 0)

-- unmute
scope.set_muted(root, "svc-a", false)
H.check("unmute: svc-a is back", H.same(scope.muted(root), { "docs" }) and vim.tbl_contains(listed(), "svc-a/a.c:2"))
-- a broken file
vim.fn.writefile({ "{ not json" }, file)
notes = {}
H.check("broken file: reads as nothing muted", H.same(scope.muted(root), {}))
local bad = vim.fn.glob(root .. "/.revai/review/scope.json.bad-*", false, true)
H.check("broken file: kept as .bad-<time>, and the owner is told", #bad == 1 and notes[1] ~= nil and notes[1]:find("scope", 1, true) ~= nil, { bad, notes })
scope.set_muted(root, "docs", true)

-- entries
local list = walk.list({ all = true })
scope.set_muted(root, "ghost", true)
local entries = scope.entries(root, list)
local flat = {}
for _, e in ipairs(entries) do
  flat[#flat + 1] = ("%s=%d%s"):format(e.path, e.files, e.muted and "!" or "")
end
H.check(
  "entries: first folder of each changed file, counts, muted flag, muted names with no changes",
  H.same(flat, { "docs=2!", "ghost=0!", "loose.md=1", "newrepo=1", "plain=1", "sub=1", "svc-a=2", "svc-b=1", "t.sh=1" }),
  flat
)
scope.set_muted(root, "ghost", false)

-- the walk, key by key
vim.cmd("edit " .. vim.fn.fnameescape(ws .. "/svc-a/a.c"))
vim.api.nvim_win_set_cursor(0, { 2, 0 })
local function here()
  return rel(real(vim.api.nvim_buf_get_name(0))) .. ":" .. vim.fn.line(".")
end
walk.go("next")
H.check("go next: the next file of the same repo", here() == "svc-a/u.c:1", here())
walk.go("next")
H.check("go next: on into the next repo", here() == "svc-b/b.c:2", here())
scope.set_muted(root, "t.sh", true)
notes = {}
walk.go("next")
H.check("go next: the last one wraps to the first that is not muted", here() == "loose.md:1" and notes[1] == "Last change: back to the first", { here(), notes })
scope.set_muted(root, "t.sh", false)
walk.go("prev")
H.check("go prev from the first wraps to the last", here() == "t.sh:2", here())

-- a missing base name in some repos
sh(ws, "branch", "topic")
H.check("base: topic exists in the root repo", base.set("topic", ws))
got, why = listed()
local _, _, skipped = walk.list()
H.check("base missing in some repos: the root repo is listed, the others are named as skipped", skipped ~= nil and H.same(skipped, { "newrepo", "sub", "svc-a", "svc-b" }), skipped)
notes = {}
vim.api.nvim_win_set_cursor(0, { 1, 0 })
walk.go("next")
H.check("go: tells which repos were skipped", notes[1] ~= nil and notes[1]:find("svc-a", 1, true) ~= nil, notes)
base.set(nil, ws)

-- the picker
scope.set_muted(root, "docs", false)
notes = {}
ui.open()
local pbuf = vim.api.nvim_get_current_buf()
H.check("picker: opens a window of its own", vim.bo[pbuf].filetype == "revai-scope" and vim.api.nvim_win_get_config(0).relative ~= "")
local lines = vim.api.nvim_buf_get_lines(pbuf, 0, -1, false)
H.check("picker: one line per entry, on or off, name, count", #lines == 8 and lines[1]:match("^%s*on%s+docs%s+2 files") ~= nil and lines[2]:match("^%s*on%s+loose%.md%s+1 file$") ~= nil, lines)
vim.api.nvim_win_set_cursor(0, { 1, 0 })
local enter = vim.fn.maparg("<CR>", "n", false, true)
enter.callback()
lines = vim.api.nvim_buf_get_lines(pbuf, 0, -1, false)
H.check("picker: Enter turns the line off, and saves", lines[1]:match("^%s*off%s+docs") ~= nil and H.same(scope.muted(root), { "docs" }), { lines[1], scope.muted(root) })
H.check("picker: the cursor stays on the line", vim.api.nvim_win_get_cursor(0)[1] == 1)
enter.callback()
H.check("picker: Enter again turns it on", vim.api.nvim_buf_get_lines(pbuf, 0, 1, false)[1]:match("^%s*on%s+docs") ~= nil and H.same(scope.muted(root), {}))
local win = vim.api.nvim_get_current_win()
vim.fn.maparg("q", "n", false, true).callback()
H.check("picker: q closes it", not vim.api.nvim_win_is_valid(win))

-- the command
vim.cmd("RevaiReview scope")
H.check("command: RevaiReview scope opens the picker", vim.bo.filetype == "revai-scope")
vim.fn.maparg("<Esc>", "n", false, true).callback()
local comp = vim.fn.getcompletion("RevaiReview sc", "cmdline")
H.check("command: completes the word scope", vim.tbl_contains(comp, "scope"), comp)

-- nothing to show
vim.cmd("cd " .. vim.fn.fnameescape(top .. "/subsrc"))
notes = {}
ui.open()
H.check("picker: a folder with no changes says so and opens nothing", vim.bo.filetype ~= "revai-scope" and notes[1] ~= nil, notes)

-- outside the folder Neovim was opened in: only that file's repo, as before
vim.cmd("cd " .. vim.fn.fnameescape(top .. "/subsrc"))
vim.cmd("edit " .. vim.fn.fnameescape(ws .. "/svc-b/b.c"))
got = listed()
H.check("a file outside the folder: only its own repo", H.same(got, { "svc-b/b.c:2" }), got)

-- the status line
local review = require("revai.review")
vim.cmd("cd " .. vim.fn.fnameescape(ws))
vim.g.revai_review_muted = nil
scope.set_muted(root, "docs", true)
vim.g.revai_review_muted = nil -- as if Neovim was just started
review.enable()
H.check("review on: the status variable counts the muted paths", vim.g.revai_review_muted == 1, vim.g.revai_review_muted)
review.disable()
H.check("review off: the status variable is cleared", vim.g.revai_review_muted == nil, vim.g.revai_review_muted)
scope.set_muted(root, "docs", false)

vim.cmd("cd " .. vim.fn.fnameescape(old_cwd))
