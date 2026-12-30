local H = require("helper")
local store = require("revai.notes.store")
local signs = require("revai.notes.signs")
require("revai.review.colors").setup()

local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end

local repo = vim.fn.tempname()
vim.fn.mkdir(repo, "p")
sh(repo, "init", "-q")
vim.fn.writefile({ "l1", "l2", "l3", "l4", "l5", "l6" }, repo .. "/a.c")
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.c"))
local buf = vim.api.nvim_get_current_buf()
local root = store.root(repo)
local s = store.open(root)
local n1 = store.add(s, { file = "a.c", line = 2, end_line = 2, code = { "l2" }, text = "one" })
local n2 = store.add(s, { file = "a.c", line = 4, end_line = 5, code = { "l4", "l5" }, text = "two" })
local n3 = store.add(s, { file = "a.c", line = 6, end_line = 6, code = { "gone" }, text = "stale one" })
local n4 = store.add(s, { file = "other.c", line = 1, end_line = 1, code = { "l1" }, text = "other file" })
store.mark_sent(s, { n2.id })

local function sign_marks()
  local out = {}
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, signs.ns, 0, -1, { details = true })) do
    out[#out + 1] = { row = m[2], text = vim.trim(m[4].sign_text or ""), hl = m[4].sign_hl_group }
  end
  table.sort(out, function(a, b)
    return a.row < b.row
  end)
  return out
end

signs.attach(buf, s)
local m = sign_marks()
H.check("one sign per note of this file", #m == 3, m)
H.check("a normal note", m[1].row == 1 and m[1].text == "✎" and m[1].hl == "RevaiNoteSign", m[1])
H.check("a sent note", m[2].row == 3 and m[2].text == "✎" and m[2].hl == "RevaiNoteSent", m[2])
H.check("a stale note shows ? on its stored line", m[3].row == 5 and m[3].text == "?" and m[3].hl == "RevaiNoteStale", m[3])

-- lines move: sync writes the new lines back
vim.api.nvim_buf_set_lines(buf, 0, 0, false, { "new1", "new2" })
signs.sync(buf, s)
local re = store.open(root)
local by_id = {}
for _, n in ipairs(re.notes) do
  by_id[n.id] = n
end
H.check("sync: the lines moved by 2, also on disk", by_id.n1.line == 4 and by_id.n2.line == 6 and by_id.n2.end_line == 7, { by_id.n1, by_id.n2 })
H.check("sync: a stale note keeps its stored line", by_id.n3.line == 6, by_id.n3)

-- at
H.check("at: the first line of a range", signs.at(buf, 6) and signs.at(buf, 6).id == "n2")
H.check("at: the last line of a range", signs.at(buf, 7) and signs.at(buf, 7).id == "n2")
H.check("at: a line with no note", signs.at(buf, 5) == nil)

-- attach again after a reload finds moved code by itself
local fresh = store.open(root)
signs.attach(buf, fresh)
m = sign_marks()
H.check("attach after the move puts the signs on the new rows", m[1].row == 3 and m[2].row == 5, m)

signs.detach(buf)
H.check("detach clears the signs", #sign_marks() == 0)
H.check("at after detach is nil", signs.at(buf, 4) == nil)
