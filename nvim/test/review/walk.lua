local H = require("helper")
vim.g.mapleader = " "
local walk = require("revai.review.walk")
local review = require("revai.review")

local notes = {}
vim.notify = function(msg)
  notes[#notes + 1] = msg
end

local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end
local function real(p)
  return vim.uv.fs_realpath(p) or p
end

local repo = vim.fn.tempname()
vim.fn.mkdir(repo, "p")
sh(repo, "init", "-q")
vim.fn.writefile({ "a1", "a2", "a3", "a4", "a5" }, repo .. "/a.c")
vim.fn.writefile({ "b1", "b2", "b3" }, repo .. "/b.c")
sh(repo, "add", ".")
sh(repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "init")
vim.fn.writefile({ "a1", "A2", "a3", "a4", "A5" }, repo .. "/a.c")
vim.fn.writefile({ "B1", "b2", "b3" }, repo .. "/b.c")
vim.fn.writefile({ "new" }, repo .. "/c.c")

local A, B, C = real(repo .. "/a.c"), real(repo .. "/b.c"), real(repo .. "/c.c")
local function here()
  return real(vim.api.nvim_buf_get_name(0)), vim.fn.line(".")
end

vim.cmd("edit " .. vim.fn.fnameescape(A))
local list = walk.list()
local got = {}
for _, b in ipairs(list or {}) do
  got[#got + 1] = vim.fn.fnamemodify(b.file, ":t") .. ":" .. b.line
end
H.check("list: file order, then line order, untracked file last at line 1", H.same(got, { "a.c:2", "a.c:5", "b.c:1", "c.c:1" }), got)

vim.api.nvim_win_set_cursor(0, { 2, 0 })
walk.go("next")
local f, l = here()
H.check("next: to the next block in the same file", f == A and l == 5, { f, l })
walk.go("next")
f, l = here()
H.check("next: to the first block of the next file", f == B and l == 1, { f, l })
walk.go("next")
f, l = here()
H.check("next: to the untracked file", f == C and l == 1, { f, l })
notes = {}
walk.go("next")
f, l = here()
H.check("next at the end wraps to the first", f == A and l == 2 and notes[1] == "Last change: back to the first", { f, l, notes })

vim.api.nvim_win_set_cursor(0, { 1, 0 })
notes = {}
walk.go("prev")
f, l = here()
H.check("prev at the start wraps to the last", f == C and l == 1 and notes[1] == "First change: on to the last", { f, l, notes })
walk.go("prev")
f, l = here()
H.check("prev: back to the previous file", f == B and l == 1, { f, l })

-- a window with a neo-tree git status buffer, and no neo-tree installed: no error
local tree = vim.api.nvim_create_buf(false, true)
vim.bo[tree].filetype = "neo-tree"
vim.b[tree].neo_tree_source = "git_status"
vim.cmd("vsplit")
vim.api.nvim_win_set_buf(0, tree)
vim.cmd("wincmd p")
vim.cmd("edit " .. vim.fn.fnameescape(A))
vim.api.nvim_win_set_cursor(0, { 2, 0 })
local ok, err = pcall(walk.go, "next")
H.check("a neo-tree window without neo-tree installed does not break the walk", ok, err)
vim.cmd("only")

-- a clean repo: no changes
local clean = vim.fn.tempname()
vim.fn.mkdir(clean, "p")
sh(clean, "init", "-q")
vim.fn.writefile({ "x" }, clean .. "/x.c")
sh(clean, "add", ".")
sh(clean, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "init")
vim.cmd("edit " .. vim.fn.fnameescape(clean .. "/x.c"))
notes = {}
walk.go("next")
H.check("no changes: says so and stays", notes[1] == "No changed blocks" and select(2, here()) == 1, notes)

-- outside a repo
local plain = vim.fn.tempname()
vim.fn.mkdir(plain, "p")
vim.fn.writefile({ "p" }, plain .. "/p.c")
vim.cmd("edit " .. vim.fn.fnameescape(plain .. "/p.c"))
H.check("outside a repo: list is nil", walk.list() == nil)
notes = {}
ok, err = pcall(walk.go, "next")
H.check("outside a repo: go does not throw and says so", ok and notes[1] == "No changed blocks", { ok, err, notes })

-- keys
pcall(vim.keymap.del, "n", "<leader>j")
pcall(vim.keymap.del, "n", "<leader>k")
review.setup({ keys = false })
H.check("keys = false maps no walk keys", vim.fn.maparg("<leader>j", "n") == "" and vim.fn.maparg("<leader>k", "n") == "")
review.setup({ keys = true })
H.check("setup maps the walk keys", vim.fn.maparg("<leader>j", "n") ~= "" and vim.fn.maparg("<leader>k", "n") ~= "")
