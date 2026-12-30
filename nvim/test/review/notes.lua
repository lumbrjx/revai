local H = require("helper")
vim.g.mapleader = " "
vim.cmd("runtime plugin/revai.lua")
local notes = require("revai.notes")
local store = require("revai.notes.store")
local signs = require("revai.notes.signs")
local box = require("revai.notes.box")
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
local function key(k)
  vim.api.nvim_feedkeys(vim.keycode(k), "mx", false)
end
local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end
local function type_into_box(text)
  local b = box.current()
  vim.api.nvim_buf_set_lines(b.buf, 0, -1, false, vim.split(text, "\n", { plain = true }))
  key("<C-s>")
end
local function title_of(b)
  return vim.inspect(vim.api.nvim_win_get_config(b.win).title)
end
local function sign_rows(buf)
  local rows = {}
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, signs.ns, 0, -1, { details = true })) do
    rows[#rows + 1] = m[2] + 1
  end
  table.sort(rows)
  return rows
end

local repo = vim.fn.tempname()
vim.fn.mkdir(repo, "p")
sh(repo, "init", "-q")
vim.fn.writefile({ "l1", "l2", "l3", "l4", "l5" }, repo .. "/a.c")
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.c"))
local buf = vim.api.nvim_get_current_buf()
local root = store.root(repo)

-- add
vim.api.nvim_win_set_cursor(0, { 3, 0 })
notes.add()
H.check("add opens a box titled with the file and line", box.current() ~= nil and title_of(box.current()):find("a.c:3", 1, true) ~= nil, box.current() and title_of(box.current()))
type_into_box("fix this")
local list = store.open(root).notes
H.check(
  "add stores the note",
  #list == 1 and list[1].file == "a.c" and list[1].line == 3 and list[1].end_line == 3 and H.same(list[1].code, { "l3" }) and list[1].text == "fix this",
  list
)
H.check("add puts a sign on the row", H.same(sign_rows(buf), { 3 }), sign_rows(buf))

-- edit the same line
notes.add()
H.check("add on a noted line opens the old text", H.same(vim.api.nvim_buf_get_lines(box.current().buf, 0, -1, false), { "fix this" }))
type_into_box("changed")
list = store.open(root).notes
H.check("saving changes the note, no duplicate", #list == 1 and list[1].text == "changed", list)
notes.add()
type_into_box("")
H.check("saving empty text removes the note and its sign", #store.open(root).notes == 0 and #sign_rows(buf) == 0)

-- a new note with empty text creates nothing
vim.api.nvim_win_set_cursor(0, { 4, 0 })
notes.add()
type_into_box("")
H.check("an empty new note creates nothing", #store.open(root).notes == 0)

-- a range
notes.add({ line = 2, end_line = 3 })
H.check("a range note shows its first line in the title", title_of(box.current()):find("a.c:2", 1, true) ~= nil)
type_into_box("two lines")
list = store.open(root).notes
H.check("a range note keeps both lines of code", #list == 1 and list[1].end_line == 3 and H.same(list[1].code, { "l2", "l3" }), list)
notes.remove()
H.check("remove on a line outside the note says so", said("no note on this line"), msgs)
vim.api.nvim_win_set_cursor(0, { 3, 0 })
notes.remove()
H.check("remove deletes the note and its sign", #store.open(root).notes == 0 and #sign_rows(buf) == 0)

-- the visual key
pcall(vim.keymap.del, "n", "<leader>vn")
pcall(vim.keymap.del, "x", "<leader>vn")
notes.setup({ keys = true })
vim.api.nvim_win_set_cursor(0, { 2, 0 })
key("Vj<Space>vn")
H.check("the visual key opens a box for the selected range", box.current() ~= nil and title_of(box.current()):find("a.c:2", 1, true) ~= nil, box.current() and title_of(box.current()))
type_into_box("from visual")
list = store.open(root).notes
H.check("the visual key stores both lines", #list == 1 and list[1].line == 2 and list[1].end_line == 3, list)

-- signs follow the file: attach on open, sync on write
vim.cmd("enew")
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.c"))
buf = vim.api.nvim_get_current_buf()
H.check("opening a file shows its note signs", H.same(sign_rows(buf), { 2 }), sign_rows(buf))
vim.api.nvim_buf_set_lines(buf, 0, 0, false, { "top" })
vim.cmd("write")
H.check("writing syncs the moved line to the store", store.open(root).notes[1].line == 3, store.open(root).notes)

-- list
msgs = {}
notes.add({ line = 6, end_line = 6 })
type_into_box("last line note\nsecond")
store.mark_sent(notes.store(buf), { store.open(root).notes[1].id })
notes.refresh(notes.store(buf))
notes.list()
local lbuf, lwin = vim.api.nvim_get_current_buf(), vim.api.nvim_get_current_win()
local lines = vim.api.nvim_buf_get_lines(lbuf, 0, -1, false)
H.check("list shows one line per note, sent ones with a check", #lines == 2 and lines[1]:find("✓", 1, true) and lines[1]:find("a.c:3", 1, true) and lines[2]:find("a.c:6", 1, true) and lines[2]:find("last line note", 1, true) and not lines[2]:find("second", 1, true), lines)
vim.api.nvim_win_set_cursor(lwin, { 2, 0 })
key("<CR>")
H.check("enter jumps to the note", vim.api.nvim_buf_get_name(0):find("a.c", 1, true) ~= nil and vim.fn.line(".") == 6, { vim.api.nvim_buf_get_name(0), vim.fn.line(".") })
notes.list()
key("d")
H.check("d deletes the entry", #store.open(root).notes == 1, store.open(root).notes)
key("q")
H.check("q closes the list", vim.api.nvim_get_current_win() ~= lwin)

-- clear sent
vim.cmd("RevaiNote clear")
H.check(":RevaiNote clear removes the sent notes", #store.open(root).notes == 1 and store.open(root).notes[1].sent_at == nil, store.open(root).notes)
vim.api.nvim_win_set_cursor(0, { 6, 0 })
notes.remove()
msgs = {}
notes.list()
H.check("an empty store says no notes yet", said("no notes yet"), msgs)

-- outside a repo
local plain = vim.fn.tempname()
vim.fn.mkdir(plain, "p")
vim.fn.writefile({ "p" }, plain .. "/p.c")
vim.cmd("edit " .. vim.fn.fnameescape(plain .. "/p.c"))
msgs = {}
notes.add()
H.check("outside a repo: a message and no box", said("not in a git repo") and box.current() == nil, msgs)

-- commands
msgs = {}
local ok = pcall(vim.cmd, "RevaiNote nonsense")
H.check(":RevaiNote with a bad argument reports and does not throw", ok and said("nonsense"), msgs)
H.check("the command exists", vim.fn.exists(":RevaiNote") == 2)

H.check(":RevaiNote completes target", vim.tbl_contains(vim.fn.getcompletion("RevaiNote ", "cmdline"), "target"), vim.fn.getcompletion("RevaiNote ", "cmdline"))
