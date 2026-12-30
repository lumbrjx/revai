local H = require("helper")
local blocks = require("revai.review.blocks")
local render = require("revai.review.render")
require("revai.review.colors").setup()

local function new_buf(lines)
  local buf = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  local win = vim.api.nvim_get_current_win()
  vim.api.nvim_win_set_buf(win, buf)
  return buf, win
end

local function marks(buf)
  local out = {}
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, render.ns, 0, -1, { details = true })) do
    out[#out + 1] = { row = m[2], col = m[3], d = m[4] }
  end
  return out
end

local function hl_has(h, name)
  if h == nil then
    return false
  end
  if type(h) == "table" then
    return vim.tbl_contains(h, name)
  end
  return h == name
end

local function row_text(row)
  local t = {}
  for _, c in ipairs(row) do
    t[#t + 1] = c[1]
  end
  return table.concat(t)
end

local function row_width(row)
  return vim.fn.strdisplaywidth(row_text(row))
end

local function with_group(ms, group)
  local out = {}
  for _, m in ipairs(ms) do
    if m.d.hl_group == group then
      out[#out + 1] = m
    end
  end
  return out
end

local function virt_marks(ms)
  local out = {}
  for _, m in ipairs(ms) do
    if m.d.virt_lines then
      out[#out + 1] = m
    end
  end
  return out
end

local function draw(old, new, view, current, extra)
  local buf, win = new_buf(new)
  local bl = blocks.compute(old, new)
  local ctx = vim.tbl_extend("force", { buf = buf, win = win, blocks = bl, view = view or "diff", current = current }, extra or {})
  local bars = render.draw(ctx)
  return buf, win, bl, bars
end

-- replace block
do
  local old, new = { "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }
  local buf, _, bl, bars = draw(old, new, "diff", 1)
  H.check("replace: kind", bl[1].kind == "replace", bl[1].kind)
  local ms = marks(buf)
  local v = virt_marks(ms)
  H.check("replace: one virtual mark above row 2", #v == 1 and v[1].row == 1 and v[1].d.virt_lines_above == true and #v[1].d.virt_lines == 1, v)
  H.check("replace: the old text is drawn", v[1] and row_text(v[1].d.virt_lines[1]):find("alpha beta", 1, true) ~= nil, v[1] and row_text(v[1].d.virt_lines[1]))
  local green = with_group(ms, "ReviewAddRow")
  H.check("replace: both new rows are green", #green == 2 and green[1].row == 1 and green[2].row == 2 and green[1].d.hl_eol == true, green)
  H.check("replace: bars of the current block", H.same(bars, { [2] = "│", [3] = "╰" }), bars)
  local glyph
  for _, c in ipairs(v[1].d.virt_lines[1]) do
    if c[1] == "╭" then
      glyph = c
    end
  end
  H.check("replace: the old row starts the bar", glyph and hl_has(glyph[2], "ReviewBar"), v[1].d.virt_lines[1])
  local red_chunks = 0
  for _, c in ipairs(v[1].d.virt_lines[1]) do
    if hl_has(c[2], "ReviewDelRow") then
      red_chunks = red_chunks + 1
    end
  end
  H.check("replace: the old row is red", red_chunks >= 1)
end

-- not current: no bars
do
  local _, _, _, bars = draw({ "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }, "diff", nil)
  H.check("no current block gives no bars", H.same(bars, {}), bars)
end

-- added
do
  local buf = draw({ "a", "c" }, { "a", "NEW", "c" }, "diff", nil)
  local ms = marks(buf)
  H.check("added: one green row, no virtual rows", #with_group(ms, "ReviewAddRow") == 1 and #virt_marks(ms) == 0, ms)
end

-- removed: middle, end, start, empty buffer
do
  local buf = draw({ "a", "gone", "c" }, { "a", "c" }, "diff", nil)
  local v = virt_marks(marks(buf))
  H.check("removed in the middle: above the next row", #v == 1 and v[1].row == 1 and v[1].d.virt_lines_above == true, v)

  buf = draw({ "a", "b", "gone" }, { "a", "b" }, "diff", nil)
  v = virt_marks(marks(buf))
  H.check("removed at the end: below the last row", #v == 1 and v[1].row == 1 and v[1].d.virt_lines_above == false, v)

  buf = draw({ "gone", "a" }, { "a" }, "diff", nil)
  v = virt_marks(marks(buf))
  H.check("removed at the start: above row 1", #v == 1 and v[1].row == 0 and v[1].d.virt_lines_above == true, v)

  buf = draw({ "x" }, { "" }, "diff", nil)
  v = virt_marks(marks(buf))
  H.check("everything removed from a one line file", #v >= 1, v)
end

-- edit
do
  local buf = draw({ '  open("/proc/x", F);' }, { "  open(file, F);" }, "diff", nil)
  local ms = marks(buf)
  H.check("edit: yellow row", #with_group(ms, "ReviewChgRow") == 1, ms)
  local words = with_group(ms, "ReviewAddWord")
  H.check("edit: inserted word is marked", #words == 1 and words[1].col == 7 and words[1].d.end_col == 11, words)
  local inline
  for _, m in ipairs(ms) do
    if m.d.virt_text and m.d.virt_text_pos == "inline" then
      inline = m
    end
  end
  H.check("edit: deleted words shown inline", inline and inline.d.virt_text[1][1] == '"/proc/x"' and hl_has(inline.d.virt_text[1][2], "ReviewDelWord") and inline.col == 7, inline)
  H.check("edit: no old rows", #virt_marks(ms) == 0)
end

-- format
do
  local buf = draw({ "enum error_code f(int a,", "          bool *b);" }, { "enum error_code", "f(int a,", "      bool *b);" }, "diff", nil)
  local ms = marks(buf)
  H.check(
    "format: no tint",
    #with_group(ms, "ReviewAddRow") == 0 and #with_group(ms, "ReviewDelRow") == 0 and #with_group(ms, "ReviewChgRow") == 0,
    ms
  )
  local note
  for _, m in ipairs(ms) do
    if m.d.virt_text and m.d.virt_text[1][1]:find("format only", 1, true) then
      note = m
    end
  end
  H.check("format: a quiet note on the first row", note and note.row == 0 and note.d.virt_text_pos == "eol", ms)
end

-- width of drawn old rows
do
  local old, new = { "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }
  local buf, win = new_buf(new)
  local bl = blocks.compute(old, new)
  render.draw({ buf = buf, win = win, blocks = bl, view = "diff" })
  local v = virt_marks(marks(buf))
  H.check("old row fills the window width", row_width(v[1].d.virt_lines[1]) == vim.api.nvim_win_get_width(win), row_width(v[1].d.virt_lines[1]))
  vim.cmd("vsplit")
  local narrow = vim.api.nvim_get_current_win()
  vim.api.nvim_win_set_width(narrow, 30)
  vim.api.nvim_win_set_buf(narrow, buf)
  render.draw({ buf = buf, win = narrow, blocks = bl, view = "diff" })
  v = virt_marks(marks(buf))
  H.check("old row fills a narrow window", row_width(v[1].d.virt_lines[1]) == 30, row_width(v[1].d.virt_lines[1]))
  vim.cmd("only")
end

-- long line, no negative padding
do
  local long = string.rep("x", 200)
  local ok, err = pcall(draw, { "a", long, "c" }, { "a", "gamma delta", "c" }, "diff", nil)
  H.check("a 200 character old line does not fail", ok, err)
end

-- tabs
do
  local buf = draw({ "a", "\tx = 1;", "c" }, { "a", "completely different", "c" }, "diff", nil)
  local v = virt_marks(marks(buf))
  local has_tab = false
  for _, c in ipairs(v[1].d.virt_lines[1]) do
    if c[1]:find("\t", 1, true) then
      has_tab = true
    end
  end
  H.check("no tab characters in drawn rows", not has_tab, v[1].d.virt_lines[1])
end

-- old row colours come from old_syntax
do
  local old, new = { "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }
  local buf = draw(old, new, "diff", nil, {
    old_syntax = function(lnum)
      return { { text = "alpha", hl = "@keyword.c" }, { text = " beta" } }
    end,
  })
  local v = virt_marks(marks(buf))
  local found
  for _, c in ipairs(v[1].d.virt_lines[1]) do
    if c[1] == "alpha" then
      found = c
    end
  end
  H.check("old row uses the syntax colours", found and hl_has(found[2], "@keyword.c") and hl_has(found[2], "ReviewDelRow"), v[1].d.virt_lines[1])
end

-- clear
do
  local buf = draw({ "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }, "diff", nil)
  render.clear(buf)
  H.check("clear removes all marks", #marks(buf) == 0)
end

-- ===== after view =====
local function conceal_rows(buf)
  local rows = {}
  for _, m in ipairs(marks(buf)) do
    if m.d.conceal_lines then
      rows[#rows + 1] = m.row + 1
    end
  end
  table.sort(rows)
  return rows
end

local function any_row_group(ms)
  for _, m in ipairs(ms) do
    for _, g in ipairs({ "ReviewAddRow", "ReviewDelRow", "ReviewChgRow", "ReviewAddWord" }) do
      if m.d.hl_group == g then
        return true
      end
    end
  end
  return false
end

do
  local old, new = { "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }
  local buf, _, _, bars = draw(old, new, "after", 1)
  local ms = marks(buf)
  H.check("after: no tints and no old rows", not any_row_group(ms) and #virt_marks(ms) == 0, ms)
  H.check("after: bars on the new rows", H.same(bars, { [2] = "╭", [3] = "╰" }), bars)

  buf = draw({ "a", "gone", "c" }, { "a", "c" }, "after", 1)
  local v = virt_marks(marks(buf))
  H.check("after: removed block shows a marker row", #v == 1 and row_text(v[1].d.virt_lines[1]):find("1 line removed", 1, true) ~= nil, v)
  local glyph_chunk
  for _, c in ipairs(v[1].d.virt_lines[1]) do
    if c[1] == "─" then
      glyph_chunk = c
    end
  end
  H.check("after: the marker row carries the bar when current", glyph_chunk ~= nil)

  buf = draw({ "a", "g1", "g2", "c" }, { "a", "c" }, "after", nil)
  v = virt_marks(marks(buf))
  H.check("after: marker is plural", #v == 1 and row_text(v[1].d.virt_lines[1]):find("2 lines removed", 1, true) ~= nil, v)
end

-- ===== before view =====
do
  local old, new = { "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }
  local buf, _, _, bars = draw(old, new, "before", 1)
  H.check("before: new rows are hidden", H.same(conceal_rows(buf), { 2, 3 }), conceal_rows(buf))
  local v = virt_marks(marks(buf))
  H.check("before: old rows hang above the row after the block", #v == 1 and v[1].row == 3 and v[1].d.virt_lines_above == true, v)
  H.check("before: the old text is drawn", row_text(v[1].d.virt_lines[1]):find("alpha beta", 1, true) ~= nil)
  local tinted = false
  for _, c in ipairs(v[1].d.virt_lines[1]) do
    if hl_has(c[2], "ReviewDelRow") then
      tinted = true
    end
  end
  H.check("before: no red tint", not tinted, v[1].d.virt_lines[1])
  local glyph_chunk
  for _, c in ipairs(v[1].d.virt_lines[1]) do
    if c[1] == "─" then
      glyph_chunk = c
    end
  end
  H.check("before: the bar is in the old rows", glyph_chunk ~= nil and H.same(bars, {}), { v[1].d.virt_lines[1], bars })
  H.check("before: no padding row at the end", row_width(v[1].d.virt_lines[1]) < vim.api.nvim_win_get_width(0))
end

do
  local buf = draw({ "a", "c" }, { "a", "NEW", "c" }, "before", nil)
  local v = virt_marks(marks(buf))
  H.check("before: added rows are hidden", H.same(conceal_rows(buf), { 2 }), conceal_rows(buf))
  H.check("before: an added block shows a marker", #v == 1 and row_text(v[1].d.virt_lines[1]):find("1 line added", 1, true) ~= nil, v)
end

do
  local buf = draw({ "a", "b", "alpha" }, { "a", "b", "gamma delta" }, "before", nil)
  local v = virt_marks(marks(buf))
  H.check("before: a block at the end hangs below the last visible row", #v == 1 and v[1].row == 1 and v[1].d.virt_lines_above == false, v)
end

do
  local buf = draw({ '  open("/proc/x", F);' , "z" }, { "  open(file, F);", "z" }, "before", nil)
  local v = virt_marks(marks(buf))
  H.check("before: an edit block shows its old row and hides the new row", H.same(conceal_rows(buf), { 1 }) and #v == 1 and row_text(v[1].d.virt_lines[1]):find('"/proc/x"', 1, true) ~= nil, v)

  buf = draw({ "enum error_code f(int a,", "          bool *b);", "z" }, { "enum error_code", "f(int a,", "      bool *b);", "z" }, "before", nil)
  v = virt_marks(marks(buf))
  H.check("before: a format block shows 2 old rows and hides 3 new rows", H.same(conceal_rows(buf), { 1, 2, 3 }) and #v == 1 and #v[1].d.virt_lines == 2, v)

  buf = draw({ "a", "gone", "c" }, { "a", "c" }, "before", nil)
  v = virt_marks(marks(buf))
  H.check("before: a removed block shows its old rows, hides nothing", #conceal_rows(buf) == 0 and #v == 1 and v[1].row == 1, v)
end

-- ===== final review fixes =====
do
  -- old rows start at the left edge of the window: they carry their own gutter
  local old, new = { "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }
  for _, view in ipairs({ "diff", "before" }) do
    local buf = draw(old, new, view, nil)
    local v = virt_marks(marks(buf))
    H.check(view .. ": old rows start at the left edge", #v == 1 and v[1].d.virt_lines_leftcol == true, v[1] and v[1].d)
  end
  local buf = draw({ "a", "gone", "c" }, { "a", "c" }, "after", nil)
  local v = virt_marks(marks(buf))
  H.check("after: the marker row starts at the left edge", #v == 1 and v[1].d.virt_lines_leftcol == true, v[1] and v[1].d)
end

do
  -- one block over the whole buffer: the before view still shows something
  local buf = draw({ "x" }, { "y z" }, "before", nil)
  local ms = marks(buf)
  local v = virt_marks(ms)
  H.check("before, one changed line: the old row hangs above the only row", #v == 1 and v[1].row == 0 and v[1].d.virt_lines_above == true, v)
  H.check("before, one changed line: the row is not removed", #conceal_rows(buf) == 0, conceal_rows(buf))
  local text_hidden = false
  for _, m in ipairs(ms) do
    if m.d.conceal == "" and m.row == 0 and m.col == 0 and m.d.end_col == 3 then
      text_hidden = true
    end
  end
  H.check("before, one changed line: its text is hidden", text_hidden, ms)

  buf = draw({}, { "n1", "n2", "n3" }, "before", nil)
  ms = marks(buf)
  v = virt_marks(ms)
  H.check("before, a new file: the first rows are hidden", H.same(conceal_rows(buf), { 1, 2 }), conceal_rows(buf))
  H.check("before, a new file: the marker hangs above the last row", #v == 1 and v[1].row == 2 and v[1].d.virt_lines_above == true and row_text(v[1].d.virt_lines[1]):find("3 lines added", 1, true) ~= nil, v)
end

do
  -- before view: the old rows carry no line numbers (they would repeat the numbers of the real rows)
  local old, new = { "a", "alpha beta", "c" }, { "a", "gamma", "delta", "c" }
  local buf = draw(old, new, "before", nil)
  local v = virt_marks(marks(buf))
  H.check("before: the old row has a blank number", vim.trim(v[1].d.virt_lines[1][2][1]) == "", v[1].d.virt_lines[1])
  buf = draw(old, new, "diff", nil)
  v = virt_marks(marks(buf))
  H.check("diff: the old row keeps its old number", vim.trim(v[1].d.virt_lines[1][2][1]) == "2", v[1].d.virt_lines[1])
end
