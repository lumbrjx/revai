-- Review against another base: a branch, a tag or a commit, not only HEAD.
local H = require("helper")
vim.g.mapleader = " "
vim.cmd("runtime plugin/revai.lua")
local base = require("revai.review.base")
local walk = require("revai.review.walk")
local review = require("revai.review")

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
  sh(dir, "add", ".")
  sh(dir, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", msg)
end
local function write(path, lines)
  vim.fn.mkdir(vim.fs.dirname(path), "p")
  vim.fn.writefile(lines, path)
end
local function real(p)
  return vim.uv.fs_realpath(p) or p
end

-- main: c1. feat forks at c1 and has c2. main goes on with c3.
local repo = vim.fn.tempname()
vim.fn.mkdir(repo, "p")
sh(repo, "init", "-q", "-b", "main")
write(repo .. "/a.txt", { "one", "two" })
write(repo .. "/other.txt", { "o" })
commit(repo, "c1")
local fork = sh(repo, "rev-parse", "HEAD")
sh(repo, "switch", "-q", "-c", "feat")
write(repo .. "/a.txt", { "one", "TWO", "three" })
write(repo .. "/new.txt", { "n" })
commit(repo, "c2")
sh(repo, "switch", "-q", "main")
write(repo .. "/other.txt", { "O" })
commit(repo, "c3")
sh(repo, "switch", "-q", "feat")
write(repo .. "/a.txt", { "one", "TWO", "three", "four" }) -- not committed

H.check("ref: HEAD by default", base.ref() == "HEAD", base.ref())
H.check("default: the lines are the HEAD lines", H.same(base.lines(repo .. "/a.txt"), { "one", "TWO", "three" }), base.lines(repo .. "/a.txt"))
H.check("rev: HEAD needs no git and gives HEAD", base.rev(repo) == "HEAD")

-- set
local ok, err = base.set("main", repo)
H.check("set main: accepted", ok == true and base.ref() == "main", { ok, err })
H.check("rev: the fork point of main and HEAD, not the tip of main", base.rev(repo) == fork, { base.rev(repo), fork })
H.check("lines: the file as the fork point has it", H.same(base.lines(repo .. "/a.txt"), { "one", "two" }), base.lines(repo .. "/a.txt"))
H.check("lines: a file main changed later shows the old text from the fork", H.same(base.lines(repo .. "/other.txt"), { "o" }), base.lines(repo .. "/other.txt"))
H.check("lines: a file added on the branch is all new", H.same(base.lines(repo .. "/new.txt"), {}), base.lines(repo .. "/new.txt"))

ok, err = base.set("no-such-branch", repo)
H.check("set an unknown name: refused, with a reason", ok == false and type(err) == "string" and err:find("no-such-branch", 1, true) ~= nil, { ok, err })
H.check("set an unknown name: the base stays", base.ref() == "main")
ok = base.set("-x", repo)
H.check("set a name that looks like an option: refused", ok == false and base.ref() == "main")
ok = base.set("HEAD~1", repo)
H.check("set HEAD~1: a commit before HEAD", ok == true and H.same(base.lines(repo .. "/a.txt"), { "one", "two" }), base.lines(repo .. "/a.txt"))
sh(repo, "tag", "v1", fork)
ok = base.set("v1", repo)
H.check("set a tag", ok == true and base.rev(repo) == fork)
local names = base.names(repo)
H.check("names: branches and tags", vim.tbl_contains(names, "main") and vim.tbl_contains(names, "feat") and vim.tbl_contains(names, "v1"), names)

-- a repo that has no such name
local other = vim.fn.tempname()
vim.fn.mkdir(other, "p")
sh(other, "init", "-q", "-b", "trunk")
write(other .. "/z.txt", { "z" })
commit(other, "z")
base.set("main", repo)
local lines, why = base.lines(other .. "/z.txt")
H.check("another repo without that name: nil and the reason 'ref'", lines == nil and why == "ref", { lines, why })
local plain = vim.fn.tempname()
write(plain .. "/p.txt", { "p" })
lines, why = base.lines(plain .. "/p.txt")
H.check("outside a repo: nil and the reason 'repo'", lines == nil and why == "repo", { lines, why })

-- reset
ok = base.set(nil, repo)
H.check("set nil: back to HEAD", ok == true and base.ref() == "HEAD")

-- walk
base.set("main", repo)
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.txt"))
local got = {}
for _, b in ipairs(walk.list() or {}) do
  got[#got + 1] = vim.fn.fnamemodify(b.file, ":t") .. ":" .. b.line
end
H.check("walk against main: committed and uncommitted changes, new file at line 1", H.same(got, { "a.txt:2", "new.txt:1" }), got)
base.set(nil, repo)
got = {}
for _, b in ipairs(walk.list() or {}) do
  got[#got + 1] = vim.fn.fnamemodify(b.file, ":t") .. ":" .. b.line
end
H.check("walk against HEAD: only the uncommitted change", H.same(got, { "a.txt:4" }), got)
base.set("main", repo)
vim.cmd("edit " .. vim.fn.fnameescape(other .. "/z.txt"))
local none, why_none = walk.list()
H.check("walk in a repo that lacks the name: nil and 'ref'", none == nil and why_none == "ref", { none, why_none })
notes = {}
walk.go("next")
H.check("walk.go in that repo: says the name is missing", notes[1] ~= nil and notes[1]:find("main", 1, true) ~= nil, notes)
base.set(nil, repo)
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.txt"))

-- the controller
base.set(nil, repo)
notes = {}
review.set_base("main")
H.check("review.set_base: turns review on", review.is_on(), notes)
H.check("review.set_base: the status variable holds the name", vim.g.revai_review_base == "main", vim.g.revai_review_base)
local buf = vim.api.nvim_get_current_buf()
local kinds = {}
for _, b in ipairs(review.blocks(buf)) do
  kinds[#kinds + 1] = b.kind .. ":" .. b.new_start
end
H.check("review.set_base: the blocks are against the fork point", #kinds == 1 and kinds[1]:match(":2$") ~= nil, kinds)
H.check("review.set_base: a message names the base", notes[#notes] ~= nil and notes[#notes]:find("main", 1, true) ~= nil, notes)

notes = {}
review.set_base("no-such-branch")
H.check("review.set_base unknown: error message, base stays", vim.g.revai_review_base == "main" and notes[#notes]:find("no-such-branch", 1, true) ~= nil, notes)

review.set_base(nil)
H.check("review.set_base nil: back to HEAD, variable cleared", base.ref() == "HEAD" and vim.g.revai_review_base == nil, vim.g.revai_review_base)
local after_reset = {}
for _, b in ipairs(review.blocks(buf)) do
  after_reset[#after_reset + 1] = b.kind .. ":" .. b.new_start
end
H.check("review.set_base nil: the blocks are against HEAD again", #after_reset == 1 and after_reset[1]:match(":4$") ~= nil, after_reset)

review.set_base("main")
review.disable()
H.check("disable: the base goes back to HEAD", base.ref() == "HEAD" and vim.g.revai_review_base == nil, { base.ref(), vim.g.revai_review_base })

-- when review is off, `set_base` on a bad name must not turn it on
notes = {}
review.set_base("no-such-branch")
H.check("set_base unknown while off: review stays off", not review.is_on())

-- the command
vim.cmd("RevaiReview base main")
H.check("command: RevaiReview base main", review.is_on() and base.ref() == "main", base.ref())
vim.cmd("RevaiReview base")
H.check("command: RevaiReview base alone resets to HEAD", base.ref() == "HEAD")
local complete = vim.fn.getcompletion("RevaiReview base ", "cmdline")
H.check("command: completes the names after base", vim.tbl_contains(complete, "main") and vim.tbl_contains(complete, "feat"), complete)
local first = vim.fn.getcompletion("RevaiReview ba", "cmdline")
H.check("command: completes the word base", vim.tbl_contains(first, "base"), first)
review.disable()
