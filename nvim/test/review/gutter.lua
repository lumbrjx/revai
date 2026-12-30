local H = require("helper")
local gutter = require("revai.review.gutter")
require("revai.review.colors").setup()

local function scratch(n)
  local buf = vim.api.nvim_create_buf(false, true)
  local lines = {}
  for i = 1, n do
    lines[i] = "line " .. i
  end
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  return buf
end

local function width_of(chunks)
  local w = 0
  for _, c in ipairs(chunks) do
    w = w + vim.fn.strdisplaywidth(c[1])
  end
  return w
end

local small, big = scratch(5), scratch(12000)
H.check("widths of a small buffer", H.same(gutter.widths(small), { sign = 2, number = 3 }), gutter.widths(small))
H.check("widths of a big buffer", gutter.widths(big).number == 5, gutter.widths(big))

H.check("prefix width with a label", width_of(gutter.prefix(small, "12", nil)) == 8, gutter.prefix(small, "12", nil))
H.check("prefix width with no label and a glyph", width_of(gutter.prefix(small, "", "╭")) == 8)
H.check("prefix width in a big buffer", width_of(gutter.prefix(big, "11999", "│")) == 10)
local glyph_chunk
for _, c in ipairs(gutter.prefix(small, "1", "╭")) do
  if c[1] == "╭" then
    glyph_chunk = c
  end
end
H.check("the glyph has the bar colour", glyph_chunk and glyph_chunk[2] == "ReviewBar", glyph_chunk)

-- attach and detach
local win = vim.api.nvim_get_current_win()
vim.api.nvim_win_set_buf(win, small)
vim.wo[win].statuscolumn = "%l"
vim.wo[win].relativenumber = true
vim.wo[win].signcolumn = "auto"
vim.wo[win].conceallevel = 1
vim.wo[win].concealcursor = "n"
local before = {
  statuscolumn = vim.wo[win].statuscolumn,
  signcolumn = vim.wo[win].signcolumn,
  relativenumber = vim.wo[win].relativenumber,
  conceallevel = vim.wo[win].conceallevel,
  concealcursor = vim.wo[win].concealcursor,
}
gutter.attach(win)
H.check(
  "attach changes the options",
  vim.wo[win].statuscolumn:find("revai.review.gutter", 1, true) ~= nil and vim.wo[win].signcolumn == "yes:1" and vim.wo[win].relativenumber == false,
  { vim.wo[win].statuscolumn, vim.wo[win].signcolumn, vim.wo[win].relativenumber }
)
gutter.attach(win) -- a second attach must not save the review values as the originals
gutter.detach(win)
local after = {
  statuscolumn = vim.wo[win].statuscolumn,
  signcolumn = vim.wo[win].signcolumn,
  relativenumber = vim.wo[win].relativenumber,
  conceallevel = vim.wo[win].conceallevel,
  concealcursor = vim.wo[win].concealcursor,
}
H.check("detach restores the five options", H.same(before, after), { before, after })
H.check("detach clears the saved variable", vim.w[win].revai_review_saved == nil)

-- the statuscolumn text
gutter.attach(win)
gutter.set_bars(small, { [3] = "╭" })
local stc = vim.wo[win].statuscolumn
local r3 = vim.api.nvim_eval_statusline(stc, { winid = win, use_statuscol_lnum = 3 })
local r4 = vim.api.nvim_eval_statusline(stc, { winid = win, use_statuscol_lnum = 4 })
H.check("the bar shows on its row", r3.str:find("╭", 1, true) ~= nil, r3.str)
H.check("no bar on other rows", r4.str:find("╭", 1, true) == nil, r4.str)
H.check("the number shows", r3.str:find("3", 1, true) ~= nil, r3.str)
gutter.set_bars(small, {})

-- conceal
gutter.conceal(win, true)
H.check("conceal on", vim.wo[win].conceallevel == 2 and vim.wo[win].concealcursor == "nvic")
gutter.conceal(win, false)
H.check("conceal off restores the saved values", vim.wo[win].conceallevel == 1 and vim.wo[win].concealcursor == "n")
gutter.detach(win)
