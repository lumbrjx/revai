-- The view of one block: <leader>gb turns only the block under the cursor into
-- the new code, then the old code, then back. The rest of the file stays as it is.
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
-- block 1: line 2 edited a little (yellow). block 2: line 6 added (green).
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
local function hidden(buf)
  local n = 0
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, render.ns, 0, -1, { details = true })) do
    if m[4].conceal_lines then
      n = n + 1
    end
  end
  return n
end
local function at(line)
  vim.api.nvim_win_set_cursor(0, { line, 0 })
end

vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.c"))
local buf, win = vim.api.nvim_get_current_buf(), vim.api.nvim_get_current_win()

-- off: the first press turns review on and changes nothing else
at(2)
review.cycle_block()
H.check("review off: the first press turns it on, no block is changed", review.is_on() and vim.g.revai_review_view == "diff" and count(buf, "ReviewChgRow") == 1, vim.g.revai_review_view)

-- the cycle on block 1
review.cycle_block()
H.check("press 1: the block shows the new code, no colours", count(buf, "ReviewChgRow") == 0 and count(buf, "ReviewDelRow") == 0, { count(buf, "ReviewChgRow"), count(buf, "ReviewDelRow") })
H.check("press 1: the other block stays in the diff", count(buf, "ReviewAddRow") == 1, count(buf, "ReviewAddRow"))
H.check("press 1: the whole-file view is still diff, the status says block", review.view() == "diff" and vim.g.revai_review_view == "block after", { review.view(), vim.g.revai_review_view })
H.check("press 1: a message says which block and which view", notes[#notes] ~= nil and notes[#notes]:find("this block", 1, true) ~= nil and notes[#notes]:find("after", 1, true) ~= nil, notes[#notes])
H.check("press 1: the file is still editable", vim.bo[buf].modifiable == true)

review.cycle_block()
H.check("press 2: the old code stands in place of the new, one row hidden", hidden(buf) == 1, hidden(buf))
H.check("press 2: the other block stays in the diff", count(buf, "ReviewAddRow") == 1)
H.check("press 2: read only, and the status says so", vim.bo[buf].modifiable == false and vim.wo[win].conceallevel == 2 and vim.g.revai_review_view == "block before", { vim.bo[buf].modifiable, vim.g.revai_review_view })
H.check("press 2: the message says read only", notes[#notes]:find("read only", 1, true) ~= nil, notes[#notes])

review.cycle_block()
H.check("press 3: back to the diff, editable again", count(buf, "ReviewChgRow") == 1 and hidden(buf) == 0 and vim.bo[buf].modifiable == true and vim.g.revai_review_view == "diff", { count(buf, "ReviewChgRow"), hidden(buf), vim.bo[buf].modifiable, vim.g.revai_review_view })

-- it sticks to the block while the cursor moves
review.cycle_block()
review.cycle_block() -- before
at(6)
vim.api.nvim_exec_autocmds("CursorMoved", { buffer = buf })
H.check("sticky: moving the cursor off the block keeps it", hidden(buf) == 1 and vim.g.revai_review_view == "block before", { hidden(buf), vim.g.revai_review_view })

-- another block takes over
review.cycle_block()
H.check("another block: it starts at the new code, the first one goes back to the diff", count(buf, "ReviewChgRow") == 1 and hidden(buf) == 0 and count(buf, "ReviewAddRow") == 0 and vim.g.revai_review_view == "block after", { count(buf, "ReviewChgRow"), hidden(buf), count(buf, "ReviewAddRow"), vim.g.revai_review_view })
H.check("another block: editable again", vim.bo[buf].modifiable == true)

-- the whole-file switch clears it
review.cycle()
H.check("whole-file cycle: the block view is gone, the file view changes", review.view() == "after" and vim.g.revai_review_view == "after" and count(buf, "ReviewChgRow") == 0, vim.g.revai_review_view)
review.cycle()
review.cycle()
H.check("whole-file cycle back to diff", review.view() == "diff" and count(buf, "ReviewChgRow") == 1 and count(buf, "ReviewAddRow") == 1)

-- next to a whole-file view: the cycle starts from it, and the last press falls back to it
review.set_view("after")
at(2)
review.cycle_block()
H.check("file in the after view: the block goes on to before", vim.g.revai_review_view == "block before" and hidden(buf) == 1, { vim.g.revai_review_view, hidden(buf) })
review.cycle_block()
H.check("file in the after view: then diff", vim.g.revai_review_view == "block diff" and count(buf, "ReviewChgRow") == 1, { vim.g.revai_review_view, count(buf, "ReviewChgRow") })
review.cycle_block()
H.check("file in the after view: then the block follows the file again", vim.g.revai_review_view == "after" and count(buf, "ReviewChgRow") == 0, vim.g.revai_review_view)
review.set_view("diff")

-- no block under the cursor
at(1)
notes = {}
review.cycle_block()
H.check("no block here: a message, and nothing changes", notes[1] ~= nil and notes[1]:find("no changed block", 1, true) ~= nil and vim.g.revai_review_view == "diff", { notes, vim.g.revai_review_view })

-- typing clears it
at(6)
review.cycle_block()
H.check("typing test: block 2 shows the new code", count(buf, "ReviewAddRow") == 0 and vim.g.revai_review_view == "block after")
vim.api.nvim_buf_set_lines(buf, 4, 4, false, { "int x;" })
vim.api.nvim_exec_autocmds("TextChanged", { buffer = buf })
local cleared = vim.wait(600, function()
  return vim.g.revai_review_view == "diff"
end, 20)
H.check("typing: an edit puts the block back in the diff", cleared, vim.g.revai_review_view)

-- disable while a block shows the old code
vim.api.nvim_buf_set_lines(buf, 0, -1, false, { "int a;", "int B2;", "int c;", "int d;", "int e;", "int f;" })
vim.wait(300)
at(2)
review.cycle_block()
review.cycle_block()
H.check("before disable: read only", vim.bo[buf].modifiable == false)
review.disable()
H.check("disable: editable again, conceal back, no status left", vim.bo[buf].modifiable == true and vim.wo[win].conceallevel ~= 2 and vim.g.revai_review_view == nil, { vim.bo[buf].modifiable, vim.wo[win].conceallevel, vim.g.revai_review_view })

-- the keys
pcall(vim.keymap.del, "n", "<leader>gb")
pcall(vim.keymap.del, "n", "<leader>gB")
pcall(vim.keymap.del, "n", "<leader>gc")
review.setup({ keys = true })
local gb = vim.fn.maparg("<leader>gb", "n", false, true)
local gB = vim.fn.maparg("<leader>gB", "n", false, true)
local gc = vim.fn.maparg("<leader>gc", "n", false, true)
H.check("keys: <leader>gb is the block view", gb.desc ~= nil and gb.desc:lower():find("block", 1, true) ~= nil, gb.desc)
H.check("keys: <leader>gB is the whole-file view", gB.desc ~= nil and gB.desc:lower():find("file", 1, true) ~= nil, gB.desc)
H.check("keys: <leader>gc opens the scope picker", gc.desc ~= nil and gc.desc:lower():find("scope", 1, true) ~= nil, gc.desc)
gB.callback()
H.check("keys: <leader>gB turns review on, like the whole-file cycle", review.is_on() == true)
review.disable()
