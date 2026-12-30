-- The left part of the window in review mode: numbers and the block bar.
local M = {}

local SAVED = "revai_review_saved"
local STC = "%s%{%v:lua.require'revai.review.gutter'.col()%}"

-- bars[buf][lnum] = glyph, for the real rows of the current block.
local bars = {}

-- The owner's values, from the first window that was attached. A window made while review is on
-- (a split, help, quickfix) copies the review values, so this is what it goes back to.
local fallback

--- Columns used by the gutter of a drawn row: `sign + number + 3`.
---@param buf integer
---@return { sign: integer, number: integer }
function M.widths(buf)
  local n = vim.api.nvim_buf_line_count(buf)
  return { sign = 2, number = math.max(3, #tostring(n)) }
end

--- Chunks for the left part of a drawn (virtual) row.
---@param buf integer
---@param label string the old line number, or ""
---@param glyph string | nil a bar glyph
---@return table[]
function M.prefix(buf, label, glyph)
  local w = M.widths(buf)
  local num = string.rep(" ", math.max(0, w.number - vim.fn.strdisplaywidth(label))) .. label
  return {
    { string.rep(" ", w.sign) },
    { num, "ReviewOldNr" },
    { " " },
    glyph and { glyph, "ReviewBar" } or { " " },
    { " " },
  }
end

---@param buf integer
---@param map table<integer, string> row number -> glyph
function M.set_bars(buf, map)
  bars[buf] = map
end

--- The statuscolumn text after the signs, for the row being drawn.
---@return string
function M.col()
  -- Neovim sets g:statusline_winid while it draws; `nvim_eval_statusline` does not.
  local win = vim.g.statusline_winid
  if not win or win == 0 or not vim.api.nvim_win_is_valid(win) then
    win = vim.api.nvim_get_current_win()
  end
  local buf = vim.api.nvim_win_get_buf(win)
  local w = M.widths(buf)
  if vim.v.virtnum ~= 0 then
    return string.rep(" ", w.number + 3)
  end
  local lnum = vim.v.lnum
  local cursor = vim.api.nvim_win_get_cursor(win)[1]
  local group = lnum == cursor and "CursorLineNr" or "LineNr"
  local num = string.format("%" .. w.number .. "d", lnum)
  local glyph = bars[buf] and bars[buf][lnum]
  local bar = glyph and ("%#ReviewBar#" .. glyph .. "%*") or " "
  return "%#" .. group .. "#" .. num .. "%* " .. bar .. " "
end

--- Switch a window to the review gutter. The old values are saved once.
---@param win integer
function M.attach(win)
  if vim.w[win][SAVED] == nil then
    local wo = vim.wo[win]
    local current = {
      statuscolumn = wo.statuscolumn,
      signcolumn = wo.signcolumn,
      relativenumber = wo.relativenumber,
      conceallevel = wo.conceallevel,
      concealcursor = wo.concealcursor,
    }
    if current.statuscolumn == STC and fallback then
      current = vim.deepcopy(fallback) -- the window copied the review options from the window it came from
    elseif current.statuscolumn ~= STC then
      fallback = vim.deepcopy(current)
    end
    vim.w[win][SAVED] = current
  end
  vim.wo[win].statuscolumn = STC
  vim.wo[win].signcolumn = "yes:1"
  vim.wo[win].relativenumber = false
end

--- Put the saved window options back.
---@param win integer
function M.detach(win)
  local saved = vim.w[win][SAVED]
  if saved == nil then
    if vim.wo[win].statuscolumn == STC and fallback then
      saved = fallback
    else
      return
    end
  end
  for name, value in pairs(saved) do
    vim.wo[win][name] = value
  end
  vim.w[win][SAVED] = nil
end

--- Hide lines with `conceal_lines` needs these two window options.
---@param win integer
---@param on boolean
function M.conceal(win, on)
  if on then
    vim.wo[win].conceallevel = 2
    vim.wo[win].concealcursor = "nvic"
    return
  end
  local saved = vim.w[win][SAVED]
  if saved then
    vim.wo[win].conceallevel = saved.conceallevel
    vim.wo[win].concealcursor = saved.concealcursor
  end
end

return M
