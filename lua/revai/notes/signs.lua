-- Signs for the review notes of a buffer. The signs follow the lines while the file is edited.
local store = require("revai.notes.store")

local M = {}

M.ns = vim.api.nvim_create_namespace("revai_notes")

--- The sign text of a note. Can be changed with `notes.setup({ sign = ... })`.
M.text = "✎"

-- buf -> { store, marks = { [note id] = { mark, span, stale } } }
local attached = {}

--- The buffer's file relative to the repo root, with `/`. nil when the buffer is outside the repo.
---@param buf integer
---@param s RevaiStore
---@return string | nil
function M.relative(buf, s)
  local name = vim.api.nvim_buf_get_name(buf)
  if name == "" then
    return nil
  end
  local path = vim.uv.fs_realpath(name) or name
  local root = vim.uv.fs_realpath(s.root) or s.root
  if path:sub(1, #root + 1) == root .. "/" then
    return path:sub(#root + 2)
  end
  return nil
end

---@param buf integer
---@return boolean
function M.attached(buf)
  return attached[buf] ~= nil
end

---@param buf integer
function M.detach(buf)
  if vim.api.nvim_buf_is_valid(buf) then
    vim.api.nvim_buf_clear_namespace(buf, M.ns, 0, -1)
  end
  attached[buf] = nil
end

--- Put a sign on every note of the buffer's file. Notes whose code moved are found again.
---@param buf integer
---@param s RevaiStore
function M.attach(buf, s)
  M.detach(buf)
  local file = M.relative(buf, s)
  if not file then
    return
  end
  local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
  local entry = { store = s, marks = {} }
  attached[buf] = entry
  for _, n in ipairs(store.for_file(s, file)) do
    local found = store.reanchor(n, lines)
    local row = math.max(0, math.min((found or n.line) - 1, #lines - 1))
    local text, hl = M.text, "RevaiNoteSign"
    if not found then
      text, hl = "?", "RevaiNoteStale"
    elseif n.sent_at then
      hl = "RevaiNoteSent"
    end
    local mark = vim.api.nvim_buf_set_extmark(buf, M.ns, row, 0, { sign_text = text, sign_hl_group = hl, priority = 20 })
    entry.marks[n.id] = { mark = mark, span = n.end_line - n.line, stale = not found }
  end
end

local function position(buf, m)
  local pos = vim.api.nvim_buf_get_extmark_by_id(buf, M.ns, m.mark, {})
  if pos and #pos > 0 then
    return pos[1] + 1
  end
end

--- Write the current lines of the signs back to the store, where they changed.
---@param buf integer
---@param s RevaiStore
function M.sync(buf, s)
  local entry = attached[buf]
  if not entry then
    return
  end
  for id, m in pairs(entry.marks) do
    if not m.stale then
      local line = position(buf, m)
      if line then
        for _, n in ipairs(s.notes) do
          if n.id == id and n.line ~= line then
            store.set_line(s, id, line, line + m.span)
          end
        end
      end
    end
  end
end

--- The note whose lines include `line` (the first one by line number).
---@param buf integer
---@param line integer
---@return RevaiNote | nil
function M.at(buf, line)
  local entry = attached[buf]
  if not entry then
    return nil
  end
  local best, best_start
  for _, n in ipairs(entry.store.notes) do
    local m = entry.marks[n.id]
    if m then
      local start = m.stale and n.line or position(buf, m)
      if start and line >= start and line <= start + m.span and (not best_start or start < best_start) then
        best, best_start = n, start
      end
    end
  end
  return best
end

return M
