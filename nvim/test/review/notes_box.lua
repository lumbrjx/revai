local H = require("helper")
local box = require("revai.notes.box")

local function key(k)
  vim.api.nvim_feedkeys(vim.keycode(k), "mx", false)
end

local saved, cancelled, closed = {}, 0, 0
local function open(text)
  return box.open({
    title = "Note for a.c:3",
    text = text,
    on_save = function(t)
      saved[#saved + 1] = t
    end,
    on_cancel = function()
      cancelled = cancelled + 1
    end,
    on_close = function()
      closed = closed + 1
    end,
  })
end

-- Insert mode cannot be seen from a headless script (it starts when the main loop runs),
-- so we only check that the box asks for it.
local real_cmd, asked = vim.cmd, {}
vim.cmd = setmetatable({}, {
  __call = function(_, c, ...)
    asked[#asked + 1] = c
    return real_cmd(c, ...)
  end,
  __index = function(_, k)
    return real_cmd[k]
  end,
})
local b = open("")
vim.cmd = real_cmd
H.check("a floating window opens", vim.api.nvim_win_get_config(b.win).relative ~= "", vim.api.nvim_win_get_config(b.win))
H.check("the buffer is markdown", vim.bo[b.buf].filetype == "markdown")
H.check("the title is shown", vim.inspect(vim.api.nvim_win_get_config(b.win).title):find("a.c:3", 1, true) ~= nil, vim.api.nvim_win_get_config(b.win).title)
H.check("it asks to start in insert mode, at the end", vim.tbl_contains(asked, "startinsert!"), asked)
H.check("current() gives the box", box.current() and box.current().win == b.win)
H.check("opening twice gives the same window", open("other").win == b.win)

vim.api.nvim_buf_set_lines(b.buf, 0, -1, false, { "  hello  ", "second", "" })
key("<C-s>")
H.check("ctrl-s saves the trimmed text and closes the box", H.same(saved, { "hello  \nsecond" }) and not vim.api.nvim_win_is_valid(b.win), saved)
H.check("on_close ran once", closed == 1, closed)
H.check("current() is nil after closing", box.current() == nil)

b = open("keep me")
vim.wait(50)
vim.cmd("stopinsert")
vim.wait(30)
key("q")
H.check("q in normal mode cancels", cancelled == 1 and #saved == 1 and box.current() == nil, { cancelled, saved })
H.check("on_close ran for the cancel too", closed == 2, closed)

b = open("")
vim.wait(50)
vim.cmd("stopinsert")
vim.wait(30)
key("<Esc>")
H.check("escape in normal mode cancels", cancelled == 2 and box.current() == nil, cancelled)

-- insert at the cursor
b = open("a b")
vim.wait(50)
vim.api.nvim_win_set_cursor(b.win, { 1, 1 })
box.insert("X")
H.check("insert puts text at the cursor", vim.api.nvim_buf_get_lines(b.buf, 0, -1, false)[1] == "aX b", vim.api.nvim_buf_get_lines(b.buf, 0, -1, false))
box.insert("p\nq")
H.check("insert handles several lines", H.same(vim.api.nvim_buf_get_lines(b.buf, 0, -1, false), { "aXp", "q b" }), vim.api.nvim_buf_get_lines(b.buf, 0, -1, false))
box.close()
H.check("close() closes without callbacks", box.current() == nil and cancelled == 2 and #saved == 1)
box.insert("nothing") -- no box: no error

-- the window closed by hand
b = open("x")
local before = closed
vim.api.nvim_win_close(b.win, true)
vim.wait(30)
H.check("a window closed by hand resets the box", box.current() == nil and closed == before + 1, { box.current(), closed })

-- Ctrl-s is the tmux prefix for some owners: Enter and ZZ in normal mode save, ZQ cancels
b = open("one")
vim.wait(30)
vim.cmd("stopinsert")
vim.wait(30)
local before_saved = #saved
key("<CR>")
H.check("enter in normal mode saves", #saved == before_saved + 1 and saved[#saved] == "one" and box.current() == nil, saved)

b = open("two")
vim.wait(30)
vim.cmd("stopinsert")
vim.wait(30)
key("ZZ")
H.check("ZZ saves", saved[#saved] == "two" and box.current() == nil, saved)

b = open("three")
vim.wait(30)
vim.cmd("stopinsert")
vim.wait(30)
local before_cancel = cancelled
key("ZQ")
H.check("ZQ cancels", cancelled == before_cancel + 1 and saved[#saved] == "two" and box.current() == nil, { cancelled, saved })

b = open("four")
local footer = vim.inspect(vim.api.nvim_win_get_config(b.win).footer)
H.check("the footer tells how to save and cancel", footer:find("Enter", 1, true) ~= nil and footer:find("cancel", 1, true) ~= nil, footer)
box.close()
