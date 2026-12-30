-- The scope picker: a small window with one line per folder that has changes.
-- Enter turns a line on or off. q or Esc closes it.
local scope = require("revai.review.scope")
local walk = require("revai.review.walk")

local M = {}

local function count_text(n)
  if n == 0 then
    return "no changes"
  end
  return n == 1 and "1 file" or (n .. " files")
end

local function lines_of(entries)
  local width = 12
  for _, e in ipairs(entries) do
    width = math.max(width, #e.path)
  end
  local out = {}
  for _, e in ipairs(entries) do
    out[#out + 1] = (" %-3s  %-" .. width .. "s  %s"):format(e.muted and "off" or "on", e.path, count_text(e.files))
  end
  return out
end

local function render(buf, entries)
  vim.bo[buf].modifiable = true
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines_of(entries))
  vim.bo[buf].modifiable = false
end

function M.open()
  local root = scope.root()
  local entries = scope.entries(root, walk.list({ all = true }) or {})
  if #entries == 0 then
    vim.notify("revai review: no changed files, and nothing muted", vim.log.levels.INFO)
    return
  end
  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].bufhidden = "wipe"
  vim.bo[buf].filetype = "revai-scope"
  render(buf, entries)
  local width = 30
  for _, l in ipairs(lines_of(entries)) do
    width = math.max(width, vim.fn.strdisplaywidth(l))
  end
  width = math.min(width, vim.o.columns - 4)
  local height = math.min(#entries, math.max(vim.o.lines - 8, 3))
  local win = vim.api.nvim_open_win(buf, true, {
    relative = "editor",
    width = width,
    height = height,
    row = math.max(math.floor((vim.o.lines - height) / 2) - 1, 0),
    col = math.max(math.floor((vim.o.columns - width) / 2), 0),
    style = "minimal",
    border = "rounded",
    title = " Review scope ",
    footer = " Enter: on or off   q: close ",
    footer_pos = "center",
  })
  vim.wo[win].cursorline = true

  local function close()
    if vim.api.nvim_win_is_valid(win) then
      vim.api.nvim_win_close(win, true)
    end
  end
  local function toggle()
    local i = vim.api.nvim_win_get_cursor(win)[1]
    local e = entries[i]
    if not e then
      return
    end
    e.muted = not e.muted
    scope.set_muted(root, e.path, e.muted)
    render(buf, entries)
    vim.api.nvim_win_set_cursor(win, { i, 0 })
  end
  local function map(lhs, fn)
    vim.keymap.set("n", lhs, fn, { buffer = buf, nowait = true })
  end
  map("<CR>", toggle)
  map("q", close)
  map("<Esc>", close)
end

return M
