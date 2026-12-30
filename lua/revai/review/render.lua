-- Draws the blocks of a buffer with extmarks.
local blocks_mod = require("revai.review.blocks")
local gutter = require("revai.review.gutter")

local M = {}

M.ns = vim.api.nvim_create_namespace("revai_review")

function M.clear(buf)
  if vim.api.nvim_buf_is_valid(buf) then
    vim.api.nvim_buf_clear_namespace(buf, M.ns, 0, -1)
  end
end

--- Bar glyph for row `p` of `n` bar rows.
local function glyph(p, n)
  if n == 1 then
    return "─"
  elseif p == 1 then
    return "╭"
  elseif p == n then
    return "╰"
  end
  return "│"
end

--- Tabs to spaces, by display columns. Returns the text and the new column.
local function expand_tabs(text, col, tabstop)
  if not text:find("\t", 1, true) then
    return text, col + vim.fn.strdisplaywidth(text)
  end
  local out = {}
  for _, ch in ipairs(vim.fn.split(text, "\\zs")) do
    if ch == "\t" then
      local n = tabstop - (col % tabstop)
      out[#out + 1] = string.rep(" ", n)
      col = col + n
    else
      out[#out + 1] = ch
      col = col + vim.fn.strdisplaywidth(ch)
    end
  end
  return table.concat(out), col
end

--- Put whole rows (1-based, inclusive) under a highlight group.
local function tint_rows(buf, first, last, group)
  for r = first, last do
    vim.api.nvim_buf_set_extmark(buf, M.ns, r - 1, 0, {
      end_row = r,
      hl_group = group,
      hl_eol = true,
      priority = 100,
      strict = false,
    })
  end
end

--- Hang virtual rows above `anchor` (1-based), or below the last row when `anchor` is past it.
local function hang(buf, anchor, rows)
  local lc = vim.api.nvim_buf_line_count(buf)
  if anchor > lc then
    vim.api.nvim_buf_set_extmark(buf, M.ns, lc - 1, 0, { virt_lines = rows, virt_lines_above = false, virt_lines_leftcol = true })
  else
    vim.api.nvim_buf_set_extmark(buf, M.ns, anchor - 1, 0, { virt_lines = rows, virt_lines_above = true, virt_lines_leftcol = true })
  end
end

--- One drawn old row: gutter, code, and (with a tint) padding to the window width.
---@param ctx table
---@param block RevaiBlock
---@param k integer index in block.old
---@param bar_glyph string | nil
---@param tint string | nil highlight group for the row
---@param blank_number? boolean leave the number out (the before view: it would repeat the numbers of the real rows)
local function old_row(ctx, block, k, bar_glyph, tint, blank_number)
  local old_lnum = block.old_start + k - 1
  local chunks = gutter.prefix(ctx.buf, blank_number and "" or tostring(old_lnum), bar_glyph)
  local code = ctx.old_syntax and ctx.old_syntax(old_lnum) or nil
  if not code or #code == 0 then
    code = block.old[k] ~= "" and { { text = block.old[k] } } or {}
  end
  local tabstop = vim.bo[ctx.buf].tabstop
  local col = 0
  for _, c in ipairs(code) do
    local text
    text, col = expand_tabs(c.text, col, tabstop)
    if text ~= "" then
      local hl = c.hl
      if tint then
        hl = c.hl and { tint, c.hl } or tint
      end
      chunks[#chunks + 1] = { text, hl }
    end
  end
  if tint then
    local w = gutter.widths(ctx.buf)
    local avail = vim.api.nvim_win_get_width(ctx.win or 0) - (w.sign + w.number + 3)
    local pad = math.max(0, avail - col)
    if pad > 0 then
      chunks[#chunks + 1] = { string.rep(" ", pad), tint }
    end
  end
  return chunks
end

local function draw_diff_block(ctx, block, is_current, bars)
  local buf = ctx.buf
  local kind = block.kind
  local n_old = (kind == "replace" or kind == "removed") and #block.old or 0
  local n_new = kind ~= "removed" and #block.new or 0
  local n = n_old + n_new

  if n_old > 0 then
    local rows = {}
    for k = 1, n_old do
      rows[k] = old_row(ctx, block, k, is_current and glyph(k, n) or nil, "ReviewDelRow")
    end
    hang(buf, block.new_start, rows)
  end

  if n_new > 0 then
    if kind == "added" or kind == "replace" then
      tint_rows(buf, block.new_start, block.new_end, "ReviewAddRow")
    elseif kind == "edit" then
      tint_rows(buf, block.new_start, block.new_end, "ReviewChgRow")
      local marks = blocks_mod.word_marks(block)
      for _, m in ipairs(marks.ins) do
        local row = block.new_start + m.row - 2
        local len = #block.new[m.row]
        vim.api.nvim_buf_set_extmark(buf, M.ns, row, math.min(m.scol, len), {
          end_col = math.min(m.ecol, len),
          hl_group = "ReviewAddWord",
          priority = 1000,
        })
      end
      for _, m in ipairs(marks.del) do
        local row = block.new_start + m.row - 2
        local len = #block.new[m.row]
        vim.api.nvim_buf_set_extmark(buf, M.ns, row, math.min(m.col, len), {
          virt_text = { { m.text, "ReviewDelWord" } },
          virt_text_pos = "inline",
        })
      end
    elseif kind == "format" then
      vim.api.nvim_buf_set_extmark(buf, M.ns, block.new_start - 1, 0, {
        virt_text = { { "  format only", "ReviewNote" } },
        virt_text_pos = "eol",
      })
    end
    if is_current then
      for j = 1, n_new do
        bars[block.new_start + j - 1] = glyph(n_old + j, n)
      end
    end
  end
end

local function marker_row(ctx, kind, count, is_current)
  local text = ("%d line%s %s"):format(count, count == 1 and "" or "s", kind)
  local chunks = gutter.prefix(ctx.buf, "", is_current and "─" or nil)
  chunks[#chunks + 1] = { text, "ReviewNote" }
  return chunks
end

local function draw_after_block(ctx, block, is_current, bars)
  if block.kind == "removed" then
    hang(ctx.buf, block.new_start, { marker_row(ctx, "removed", #block.old, is_current) })
    return
  end
  if is_current then
    local n = #block.new
    for j = 1, n do
      bars[block.new_start + j - 1] = glyph(j, n)
    end
  end
end

local function draw_before_block(ctx, block, is_current)
  local buf = ctx.buf
  local lc = vim.api.nvim_buf_line_count(buf)
  local rows = {}
  if block.kind == "added" then
    rows[1] = marker_row(ctx, "added", #block.new, is_current)
  else
    local n = #block.old
    for k = 1, n do
      rows[k] = old_row(ctx, block, k, is_current and glyph(k, n) or nil, nil, true)
    end
  end
  if block.kind ~= "removed" then
    -- A block over the whole buffer would hide every row and leave nothing to hang the old rows on.
    -- Then the last row stays, with its text hidden, and the old rows hang above it.
    local whole = block.new_start <= 1 and block.new_end >= lc
    for r = block.new_start, whole and block.new_end - 1 or block.new_end do
      vim.api.nvim_buf_set_extmark(buf, M.ns, r - 1, 0, { conceal_lines = "" })
    end
    if whole then
      local len = #(vim.api.nvim_buf_get_lines(buf, lc - 1, lc, false)[1] or "")
      if len > 0 then
        vim.api.nvim_buf_set_extmark(buf, M.ns, lc - 1, 0, { end_col = len, conceal = "" })
      end
      vim.api.nvim_buf_set_extmark(buf, M.ns, lc - 1, 0, { virt_lines = rows, virt_lines_above = true, virt_lines_leftcol = true })
    elseif block.new_end < lc then
      -- The rows hang on a visible neighbour: the row after the block, else the row before it.
      vim.api.nvim_buf_set_extmark(buf, M.ns, block.new_end, 0, { virt_lines = rows, virt_lines_above = true, virt_lines_leftcol = true })
    elseif block.new_start > 1 then
      vim.api.nvim_buf_set_extmark(buf, M.ns, block.new_start - 2, 0, { virt_lines = rows, virt_lines_above = false, virt_lines_leftcol = true })
    end
  else
    hang(buf, block.new_start, rows)
  end
end

--- The view of one block: its own (the pinned block), else the view of the file.
local function view_of(ctx, block)
  local pin = ctx.pin
  if pin and pin.old_start == block.old_start and pin.new_start == block.new_start and pin.kind == block.kind then
    return pin.view
  end
  return ctx.view
end

--- Draw all blocks of a buffer. Returns the bar glyphs of the real rows of the current block.
--- `ctx.pin` gives one block its own view: `{ old_start, new_start, kind, view }`.
---@param ctx { buf: integer, win: integer?, blocks: RevaiBlock[], view: string, pin: table?, current: integer?, old_syntax: (fun(lnum: integer): table[])? }
---@return table<integer, string>
function M.draw(ctx)
  M.clear(ctx.buf)
  local bars = {}
  for _, block in ipairs(ctx.blocks) do
    local is_current = ctx.current == block.id
    local view = view_of(ctx, block)
    if view == "diff" then
      draw_diff_block(ctx, block, is_current, bars)
    elseif view == "after" then
      draw_after_block(ctx, block, is_current, bars)
    elseif view == "before" then
      draw_before_block(ctx, block, is_current)
    end
  end
  gutter.set_bars(ctx.buf, bars)
  return bars
end

return M
