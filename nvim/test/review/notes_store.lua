local H = require("helper")
local store = require("revai.notes.store")

local warnings = {}
vim.notify = function(msg, level)
  if level == vim.log.levels.WARN then
    warnings[#warnings + 1] = msg
  end
end

local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end
local function real(p)
  return vim.uv.fs_realpath(p) or p
end

local repo = vim.fn.tempname()
vim.fn.mkdir(repo .. "/sub", "p")
sh(repo, "init", "-q")
vim.fn.writefile({ "x" }, repo .. "/sub/f.c")
local root = store.root(repo .. "/sub/f.c")
H.check("root from a file in a subfolder", root == real(repo), root)
H.check("root from a folder", store.root(repo) == real(repo))
local plain = vim.fn.tempname()
vim.fn.mkdir(plain, "p")
H.check("root is nil outside a repo", store.root(plain) == nil)

-- add, save, reopen
local s = store.open(root)
local n1 = store.add(s, { file = "a.c", line = 3, end_line = 3, code = { "int c;" }, text = "fix this" })
local n2 = store.add(s, { file = "b.c", line = 1, end_line = 2, code = { "x", "y" }, text = "and `this`\nsecond line" })
H.check("ids", n1.id == "n1" and n2.id == "n2", { n1.id, n2.id })
H.check("created is a UTC time", n1.created:match("^%d%d%d%d%-%d%d%-%d%dT%d%d:%d%d:%d%dZ$") ~= nil, n1.created)
local s2 = store.open(root)
H.check("reopen gives the same notes", H.same(s2.notes, s.notes), s2.notes)
store.remove(s2, "n1")
local n3 = store.add(s2, { file = "c.c", line = 9, end_line = 9, code = { "z" }, text = "later" })
H.check("ids never repeat after a remove", n3.id == "n3", n3.id)

H.check("no tmp file is left", vim.uv.fs_stat(s.path .. ".tmp") == nil)
local exclude = table.concat(vim.fn.readfile(root .. "/.git/info/exclude"), "\n")
local _, count = exclude:gsub("%.revai/", "")
H.check(".revai/ is in .git/info/exclude exactly once", count == 1, exclude)

-- update, set_line, sent, pending, for_file
store.update(s2, "n2", "changed")
store.set_line(s2, "n2", 5, 6)
local s3 = store.open(root)
local got
for _, n in ipairs(s3.notes) do
  if n.id == "n2" then
    got = n
  end
end
H.check("update and set_line are saved", got and got.text == "changed" and got.line == 5 and got.end_line == 6, got)
H.check("update of an unknown id is false", store.update(s3, "n99", "x") == false and store.remove(s3, "n99") == false)

store.add(s3, { file = "a.c", line = 1, end_line = 1, code = { "q" }, text = "first line of a" })
store.add(s3, { file = "a.c", line = 8, end_line = 8, code = { "w" }, text = "later line of a" })
local fa = store.for_file(s3, "a.c")
H.check("for_file is sorted by line", #fa == 2 and fa[1].line == 1 and fa[2].line == 8, fa)
local p = store.pending(s3)
local order = {}
for _, n in ipairs(p) do
  order[#order + 1] = n.file .. ":" .. n.line
end
H.check("pending is in file then line order", H.same(order, { "a.c:1", "a.c:8", "b.c:5", "c.c:9" }), order)
store.mark_sent(s3, { "n2", fa[1].id })
H.check("sent notes leave pending", #store.pending(s3) == 2)
local sent = 0
for _, n in ipairs(store.open(root).notes) do
  if n.sent_at then
    sent = sent + 1
  end
end
H.check("sent_at is saved", sent == 2, sent)
store.clear_sent(s3)
H.check("clear_sent removes only sent notes", #s3.notes == 2 and #store.open(root).notes == 2)

-- a broken file
local broken = vim.fn.tempname()
vim.fn.mkdir(broken, "p")
sh(broken, "init", "-q")
local broot = store.root(broken)
vim.fn.mkdir(broot .. "/.revai/review", "p")
vim.fn.writefile({ "{ this is not json" }, broot .. "/.revai/review/notes.json")
warnings = {}
local bs = store.open(broot)
H.check("a broken file gives an empty store and one warning", #bs.notes == 0 and #warnings == 1, warnings)
local bads = vim.fn.glob(broot .. "/.revai/review/notes.json.bad-*", false, true)
H.check("the broken file is kept as notes.json.bad-*", #bads == 1 and vim.uv.fs_stat(broot .. "/.revai/review/notes.json") == nil, bads)

-- a file with one bad note keeps the good ones, and a copy of the original
vim.fn.writefile({
  vim.json.encode({
    version = 1,
    notes = {
      { id = "n1", file = "a.c", line = 1, end_line = 1, code = { "q" }, text = "ok", created = "2026-01-01T00:00:00Z" },
      { id = "n2", line = "oops" },
    },
  }),
}, broot .. "/.revai/review/notes.json")
warnings = {}
bs = store.open(broot)
H.check("a bad note is skipped, the good one stays, and the original is kept", #bs.notes == 1 and #warnings == 1 and #vim.fn.glob(broot .. "/.revai/review/notes.json.bad-*", false, true) >= 1, { bs.notes, warnings })

-- reanchor
local note = { line = 3, code = { "target" } }
local lines = { "a", "b", "target", "d", "e" }
H.check("reanchor: exact line", store.reanchor(note, lines) == 3)
H.check("reanchor: moved down by 3", store.reanchor(note, { "a", "b", "x", "y", "z", "target", "e" }) == 6)
H.check("reanchor: nearest of two matches", store.reanchor({ line = 5, code = { "t" } }, { "t", "b", "c", "d", "e", "f", "t" }) == 7)
H.check("reanchor: a tie takes the earlier line", store.reanchor({ line = 4, code = { "t" } }, { "a", "t", "c", "d", "e", "t" }) == 2)
local far = {}
for i = 1, 400 do
  far[i] = "x"
end
far[350] = "target"
H.check("reanchor: farther than 200 lines gives nil", store.reanchor({ line = 3, code = { "target" } }, far) == nil)
H.check("reanchor: two code lines", store.reanchor({ line = 1, code = { "p", "q" } }, { "a", "p", "q", "b" }) == 2)
H.check("reanchor: no match gives nil", store.reanchor(note, { "a", "b" }) == nil)

-- ===== final review fixes =====
-- two Neovim instances on one repo: nobody loses a note
local two = vim.fn.tempname()
vim.fn.mkdir(two, "p")
sh(two, "init", "-q")
local troot = store.root(two)
local sa, sb = store.open(troot), store.open(troot)
local na = store.add(sa, { file = "a.c", line = 1, end_line = 1, code = { "a" }, text = "from A" })
local nb = store.add(sb, { file = "b.c", line = 2, end_line = 2, code = { "b" }, text = "from B" })
H.check("two instances: both notes are kept, with their own ids", #store.open(troot).notes == 2 and na.id ~= nb.id, { na.id, nb.id, store.open(troot).notes })
store.mark_sent(sa, { na.id })
store.add(sb, { file = "c.c", line = 3, end_line = 3, code = { "c" }, text = "from B again" })
local final = store.open(troot).notes
local sent_ids = {}
for _, n in ipairs(final) do
  if n.sent_at then
    sent_ids[#sent_ids + 1] = n.id
  end
end
H.check("two instances: a later change keeps the other one's work", #final == 3 and H.same(sent_ids, { na.id }), final)
store.clear_sent(sb)
H.check("two instances: clear_sent removes only the sent note", #store.open(troot).notes == 2, store.open(troot).notes)
store.remove(sa, nb.id)
H.check("two instances: remove works on a note the other instance added", #store.open(troot).notes == 1, store.open(troot).notes)
