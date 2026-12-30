local H = require("helper")
local base = require("revai.review.base")

local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end
local function write(path, lines)
  vim.fn.mkdir(vim.fs.dirname(path), "p")
  vim.fn.writefile(lines, path)
end

local dir = vim.fn.tempname()
vim.fn.mkdir(dir, "p")
sh(dir, "init", "-q")

write(dir .. "/early.txt", { "x" })
H.check("repo with no commits: untracked file gives {}", H.same(base.lines(dir .. "/early.txt"), {}), base.lines(dir .. "/early.txt"))

write(dir .. "/a.txt", { "one", "two" })
write(dir .. "/c d.txt", { "sp ace" })
write(dir .. "/sub/f.txt", { "deep" })
write(dir .. "/empty.txt", {})
sh(dir, "add", ".")
sh(dir, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "init")
write(dir .. "/a.txt", { "one", "CHANGED", "three" })

H.check("tracked file gives the HEAD lines, not the work tree", H.same(base.lines(dir .. "/a.txt"), { "one", "two" }), base.lines(dir .. "/a.txt"))
write(dir .. "/b.txt", { "new" })
H.check("untracked file gives {}", H.same(base.lines(dir .. "/b.txt"), {}))
H.check("file name with a space", H.same(base.lines(dir .. "/c d.txt"), { "sp ace" }), base.lines(dir .. "/c d.txt"))
H.check("file in a folder", H.same(base.lines(dir .. "/sub/f.txt"), { "deep" }))
H.check("empty file in HEAD gives {}", H.same(base.lines(dir .. "/empty.txt"), {}))

local plain = vim.fn.tempname()
vim.fn.mkdir(plain, "p")
vim.fn.writefile({ "z" }, plain .. "/z.txt")
H.check("outside a repo gives nil", base.lines(plain .. "/z.txt") == nil)
H.check("empty path gives nil", base.lines("") == nil)
H.check("folder that does not exist gives nil", base.lines(plain .. "/nope/x.txt") == nil)
