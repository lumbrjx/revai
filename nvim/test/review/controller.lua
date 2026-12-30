local H = require("helper")
vim.g.mapleader = " "
vim.cmd("runtime plugin/revai.lua")
local review = require("revai.review")
local render = require("revai.review.render")

local notes = {}
vim.notify = function(msg)
  notes[#notes + 1] = msg
end

local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end

local repo = vim.fn.tempname()
vim.fn.mkdir(repo, "p")
sh(repo, "init", "-q")
vim.fn.writefile({ "int a;", "int b;", "int c;", "int d;", "int e;" }, repo .. "/a.c")
sh(repo, "add", ".")
sh(repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "init")
-- work tree: line 2 edited a little (an "edit" block), line 6 added (an "added" block)
vim.fn.writefile({ "int a;", "int B2;", "int c;", "int d;", "int e;", "int f;" }, repo .. "/a.c")

local function count(buf, group)
  local n = 0
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, render.ns, 0, -1, { details = true })) do
    if m[4].hl_group == group then
      n = n + 1
    end
  end
  return n
end

local function total_marks(buf)
  return #vim.api.nvim_buf_get_extmarks(buf, render.ns, 0, -1, {})
end

local function options(win)
  return {
    statuscolumn = vim.wo[win].statuscolumn,
    signcolumn = vim.wo[win].signcolumn,
    relativenumber = vim.wo[win].relativenumber,
    conceallevel = vim.wo[win].conceallevel,
    concealcursor = vim.wo[win].concealcursor,
  }
end

vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.c"))
local buf, win = vim.api.nvim_get_current_buf(), vim.api.nvim_get_current_win()
vim.wo[win].statuscolumn = "%l"
vim.wo[win].relativenumber = true
vim.wo[win].signcolumn = "auto"
local original = options(win)

-- enable and disable
review.enable()
H.check("enable: is on, view is diff", review.is_on() and review.view() == "diff")
H.check("enable: yellow and green rows are drawn", count(buf, "ReviewChgRow") == 1 and count(buf, "ReviewAddRow") == 1, total_marks(buf))
H.check("enable: the review gutter is on", vim.wo[win].statuscolumn:find("revai.review.gutter", 1, true) ~= nil and vim.wo[win].relativenumber == false)
review.disable()
H.check("disable: window options are back", H.same(options(win), original), { options(win), original })
H.check("disable: no marks left", total_marks(buf) == 0)
H.check("disable: is off", not review.is_on())
review.disable() -- a second disable does nothing

-- views
review.enable()
review.cycle()
H.check("cycle: diff to after", review.view() == "after" and count(buf, "ReviewChgRow") == 0)
review.cycle()
H.check("cycle: after to before", review.view() == "before")
H.check("before: the buffer is read only and rows are hidden", vim.bo[buf].modifiable == false and vim.wo[win].conceallevel == 2)
local hidden = 0
for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, render.ns, 0, -1, { details = true })) do
  if m[4].conceal_lines then
    hidden = hidden + 1
  end
end
H.check("before: new rows are concealed", hidden == 2, hidden)
review.cycle()
H.check("cycle: before to diff, editable again", review.view() == "diff" and vim.bo[buf].modifiable == true)
review.cycle()
review.cycle()
review.disable() -- in the before view
H.check("disable in the before view restores modifiable and conceal", vim.bo[buf].modifiable == true and H.same(options(win), original), options(win))

-- typing is picked up after a pause, and a burst redraws once
review.enable()
local draws = 0
local real_draw = render.draw
render.draw = function(...)
  draws = draws + 1
  return real_draw(...)
end
vim.api.nvim_buf_set_lines(buf, 6, 6, false, { "int g;" })
vim.api.nvim_exec_autocmds("TextChanged", { buffer = buf })
vim.api.nvim_buf_set_lines(buf, 7, 7, false, { "int h;" })
vim.api.nvim_exec_autocmds("TextChanged", { buffer = buf })
vim.api.nvim_exec_autocmds("TextChanged", { buffer = buf })
local ok = vim.wait(500, function()
  return count(buf, "ReviewAddRow") == 3
end, 20)
vim.wait(150)
H.check("typing: the added block grows to 3 rows", ok, count(buf, "ReviewAddRow"))
H.check("typing: a burst of changes redraws once", draws == 1, draws)
render.draw = real_draw

-- the bar follows the cursor
local function glyph_on(lnum)
  local r = vim.api.nvim_eval_statusline(vim.wo[win].statuscolumn, { winid = win, use_statuscol_lnum = lnum })
  for _, g in ipairs({ "╭", "│", "╰", "─" }) do
    if r.str:find(g, 1, true) then
      return g
    end
  end
  return nil
end
vim.api.nvim_win_set_cursor(win, { 2, 0 })
vim.api.nvim_exec_autocmds("CursorMoved", {})
H.check("bar: on the edit block row", glyph_on(2) == "─" and glyph_on(4) == nil, { glyph_on(2), glyph_on(4) })
vim.api.nvim_win_set_cursor(win, { 4, 0 })
vim.api.nvim_exec_autocmds("CursorMoved", {})
H.check("bar: gone outside any block", glyph_on(2) == nil and glyph_on(4) == nil)
vim.api.nvim_win_set_cursor(win, { 7, 0 })
vim.api.nvim_exec_autocmds("CursorMoved", {})
H.check("bar: on the added block (rows 6 to 8)", glyph_on(6) == "╭" and glyph_on(7) == "│" and glyph_on(8) == "╰", { glyph_on(6), glyph_on(7), glyph_on(8) })
review.disable()

-- untracked file
vim.fn.writefile({ "x", "y", "z" }, repo .. "/new.c")
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/new.c"))
local nbuf = vim.api.nvim_get_current_buf()
review.enable()
H.check("untracked file: every row is added", count(nbuf, "ReviewAddRow") == 3, count(nbuf, "ReviewAddRow"))
review.disable()

-- not in a git repo: one message, no marks
local plain = vim.fn.tempname()
vim.fn.mkdir(plain, "p")
vim.fn.writefile({ "p", "q" }, plain .. "/z.c")
vim.cmd("edit " .. vim.fn.fnameescape(plain .. "/z.c"))
local pbuf = vim.api.nvim_get_current_buf()
notes = {}
review.enable()
H.check("no repo: no marks", total_marks(pbuf) == 0)
H.check("no repo: one message", #notes == 1 and notes[1] == "revai review: not in a git repo", notes)
vim.api.nvim_exec_autocmds("CursorMoved", {})
vim.api.nvim_exec_autocmds("FocusGained", {})
vim.wait(150)
H.check("no repo: the message is not repeated", #notes == 1, notes)
review.disable()

-- buffers that are not files
local scratch = vim.api.nvim_create_buf(false, true)
vim.api.nvim_win_set_buf(win, scratch)
local before_opts = options(win)
review.enable()
H.check("scratch buffer: options untouched, no marks", H.same(options(win), before_opts) and total_marks(scratch) == 0, options(win))
review.disable()
local unnamed = vim.api.nvim_create_buf(true, false)
vim.api.nvim_win_set_buf(win, unnamed)
before_opts = options(win)
review.enable()
H.check("unnamed buffer: options untouched, no marks", H.same(options(win), before_opts) and total_marks(unnamed) == 0, options(win))
review.disable()

-- keys and command
pcall(vim.keymap.del, "n", "<leader>gm")
pcall(vim.keymap.del, "n", "<leader>gb")
review.setup({ keys = false })
H.check("setup with keys = false maps nothing", vim.fn.maparg("<leader>gm", "n") == "" and vim.fn.maparg("<leader>gb", "n") == "")
review.setup({ keys = true })
H.check("setup maps the review keys", vim.fn.maparg("<leader>gm", "n") ~= "" and vim.fn.maparg("<leader>gb", "n") ~= "")
H.check("the command exists", vim.fn.exists(":RevaiReview") == 2)
vim.api.nvim_win_set_buf(win, buf)
vim.cmd("RevaiReview on")
H.check(":RevaiReview on", review.is_on())
vim.cmd("RevaiReview cycle")
H.check(":RevaiReview cycle", review.view() == "after")
vim.cmd("RevaiReview before")
H.check(":RevaiReview before", review.view() == "before")
notes = {}
local okc = pcall(vim.cmd, "RevaiReview nonsense")
H.check(":RevaiReview with a bad argument reports and does not throw", okc and #notes == 1 and notes[1]:find("nonsense", 1, true) ~= nil, notes)
vim.cmd("RevaiReview off")
H.check(":RevaiReview off", not review.is_on())

-- the list of changed files (neo-tree) opens with review mode, if neo-tree is there
local tree_calls = {}
vim.api.nvim_create_user_command("Neotree", function(o)
  tree_calls[#tree_calls + 1] = o.args
end, { nargs = "*" })
vim.cmd("RevaiReview on")
vim.cmd("RevaiReview off")
H.check("neo-tree: shown on enable, closed on disable", H.same(tree_calls, { "show git_status", "close" }), tree_calls)
review.setup({ tree = false })
tree_calls = {}
vim.cmd("RevaiReview on")
vim.cmd("RevaiReview off")
H.check("neo-tree: tree = false leaves it alone", #tree_calls == 0, tree_calls)
review.setup({ tree = true })

-- ===== final review fixes =====
-- windows made while review is on get the owner's options back when it is off
vim.cmd("only")
vim.cmd("edit! " .. vim.fn.fnameescape(repo .. "/a.c"))
local fwin = vim.api.nvim_get_current_win()
vim.wo[fwin].statuscolumn = "%l"
vim.wo[fwin].relativenumber = true
vim.wo[fwin].signcolumn = "auto"
vim.wo[fwin].conceallevel = 0
vim.wo[fwin].concealcursor = ""
local want = options(fwin)
review.enable()
vim.cmd("split")
local w_split = vim.api.nvim_get_current_win()
vim.cmd("new")
local w_new = vim.api.nvim_get_current_win()
review.disable()
H.check("a split of the file gets the owner's options back", H.same(options(w_split), want), { options(w_split), want })
H.check("a new scratch window gets the owner's options back", H.same(options(w_new), want), { options(w_new), want })
H.check("the first window too", H.same(options(fwin), want), options(fwin))
vim.cmd("only")

-- a redraw before the pause is over must not use old rows
sh(repo, "add", "a.c")
vim.fn.writefile({ "int a;", "int b;", "int c;" }, repo .. "/e.c")
sh(repo, "add", "e.c")
sh(repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "e")
vim.fn.writefile({ "int a;", "int renamed_variable;", "int c;" }, repo .. "/e.c")
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/e.c"))
local ebuf, ewin = vim.api.nvim_get_current_buf(), vim.api.nvim_get_current_win()
review.enable()
vim.api.nvim_win_set_cursor(ewin, { 3, 0 })
vim.api.nvim_exec_autocmds("CursorMoved", {})
vim.api.nvim_buf_set_lines(ebuf, 0, 0, false, { "top" }) -- the text moved; no event yet
vim.v.errmsg = ""
vim.api.nvim_win_set_cursor(ewin, { 2, 0 })
vim.api.nvim_exec_autocmds("CursorMoved", {})
H.check("a redraw with changed text does not fail", vim.v.errmsg == "", vim.v.errmsg)
local word_rows = {}
for _, m in ipairs(vim.api.nvim_buf_get_extmarks(ebuf, render.ns, 0, -1, { details = true })) do
  if m[4].hl_group == "ReviewAddWord" then
    word_rows[#word_rows + 1] = m[2]
  end
end
H.check("the marks follow the new rows at once", H.same(word_rows, { 2 }), word_rows)
vim.api.nvim_buf_set_lines(ebuf, 0, 2, false, {}) -- lines deleted, and the view changes before the pause is over
vim.v.errmsg = ""
review.set_view("before")
H.check("a view change right after deleting lines does not fail", vim.v.errmsg == "", vim.v.errmsg)
review.set_view("diff")
review.disable()

-- the view is shown: a message on every change, and a global for the status line
vim.cmd("only")
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.c"))
H.check("off: no view global", vim.g.revai_review_view == nil)
notes = {}
review.enable()
H.check("on: the view global says diff", vim.g.revai_review_view == "diff", vim.g.revai_review_view)
review.cycle()
H.check("cycle to after: global and message", vim.g.revai_review_view == "after" and notes[#notes] and notes[#notes]:find("after view", 1, true) ~= nil, { vim.g.revai_review_view, notes })
review.cycle()
H.check("cycle to before: the message says it is read only", vim.g.revai_review_view == "before" and notes[#notes]:find("before view", 1, true) ~= nil and notes[#notes]:find("read only", 1, true) ~= nil, notes)
review.cycle()
H.check("cycle to diff: global and message", vim.g.revai_review_view == "diff" and notes[#notes]:find("diff view", 1, true) ~= nil, notes)
review.disable()
H.check("off again: the view global is gone", vim.g.revai_review_view == nil, vim.g.revai_review_view)
