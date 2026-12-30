-- The review notes of one repo, kept in `<root>/.revai/review/notes.json`.
local M = {}

---@class RevaiNote
---@field id string
---@field file string relative to the repo root, with `/`
---@field line integer
---@field end_line integer
---@field code string[] the lines the note is about
---@field text string
---@field created string UTC time
---@field sent_at string | nil

---@class RevaiStore
---@field root string
---@field path string
---@field notes RevaiNote[]

local function git(dir, ...)
  return vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
end

--- The git work tree root of a file or a folder. nil outside a repo.
---@param path string
---@return string | nil
function M.root(path)
  local dir = path
  if vim.fn.isdirectory(path) == 0 then
    dir = vim.fs.dirname(path)
  end
  if vim.fn.isdirectory(dir) == 0 then
    return nil
  end
  local r = git(dir, "rev-parse", "--show-toplevel")
  if r.code ~= 0 then
    return nil
  end
  local root = vim.trim(r.stdout or "")
  return root ~= "" and root or nil
end

local function valid(n)
  return type(n) == "table"
    and type(n.id) == "string"
    and type(n.file) == "string"
    and type(n.line) == "number"
    and type(n.text) == "string"
end

local function normalize(n)
  return {
    id = n.id,
    file = n.file,
    line = n.line,
    end_line = type(n.end_line) == "number" and n.end_line or n.line,
    code = type(n.code) == "table" and n.code or {},
    text = n.text,
    created = type(n.created) == "string" and n.created or "",
    sent_at = type(n.sent_at) == "string" and n.sent_at or nil,
  }
end

--- Open the store of a repo. A broken file is kept as `notes.json.bad-<time>`.
---@param root string
---@return RevaiStore
function M.open(root)
  local s = { root = root, path = root .. "/.revai/review/notes.json", notes = {} }
  local f = io.open(s.path, "r")
  if not f then
    return s
  end
  local text = f:read("*a")
  f:close()
  local ok, data = pcall(vim.json.decode, text)
  if not (ok and type(data) == "table" and type(data.notes) == "table") then
    local bad = s.path .. ".bad-" .. os.time()
    os.rename(s.path, bad)
    vim.notify("revai notes: the notes file was broken, kept as " .. bad, vim.log.levels.WARN)
    return s
  end
  local skipped = 0
  for _, n in ipairs(data.notes) do
    if valid(n) then
      s.notes[#s.notes + 1] = normalize(n)
    else
      skipped = skipped + 1
    end
  end
  if skipped > 0 then
    local copy = s.path .. ".bad-" .. os.time()
    vim.fn.writefile(vim.split(text, "\n", { plain = true }), copy)
    vim.notify(("revai notes: %d broken note(s) skipped, original kept as %s"):format(skipped, copy), vim.log.levels.WARN)
  end
  return s
end

--- Read the notes from the file again. Another Neovim may have changed them.
---@param s RevaiStore
function M.reload(s)
  s.notes = M.open(s.root).notes
end

--- Keep `.revai/` out of git status: one line in `.git/info/exclude`, added once.
---@param root string
function M.ensure_excluded(root)
  if vim.fn.isdirectory(root .. "/.git") == 0 then
    return
  end
  local path = root .. "/.git/info/exclude"
  local lines = vim.fn.filereadable(path) == 1 and vim.fn.readfile(path) or {}
  for _, l in ipairs(lines) do
    if l == ".revai/" or l == ".revai" then
      return
    end
  end
  vim.fn.mkdir(root .. "/.git/info", "p")
  lines[#lines + 1] = ".revai/"
  vim.fn.writefile(lines, path)
end

--- Write the notes: a temp file first, then a rename over the real file.
---@param s RevaiStore
function M.save(s)
  vim.fn.mkdir(vim.fs.dirname(s.path), "p")
  local tmp = s.path .. ".tmp"
  local f = assert(io.open(tmp, "w"))
  f:write(vim.json.encode({ version = 1, notes = s.notes }))
  f:close()
  assert(os.rename(tmp, s.path))
  M.ensure_excluded(s.root)
end

local function find(s, id)
  for i, n in ipairs(s.notes) do
    if n.id == id then
      return n, i
    end
  end
end

---@param s RevaiStore
---@param fields { file: string, line: integer, end_line: integer, code: string[], text: string }
---@return RevaiNote
function M.add(s, fields)
  M.reload(s)
  local top = 0
  for _, n in ipairs(s.notes) do
    top = math.max(top, tonumber(n.id:match("^n(%d+)$")) or 0)
  end
  local note = {
    id = "n" .. (top + 1),
    file = fields.file,
    line = fields.line,
    end_line = fields.end_line or fields.line,
    code = fields.code or {},
    text = fields.text,
    created = os.date("!%Y-%m-%dT%H:%M:%SZ"),
  }
  s.notes[#s.notes + 1] = note
  M.save(s)
  return note
end

---@return boolean
function M.update(s, id, text)
  M.reload(s)
  local n = find(s, id)
  if not n then
    return false
  end
  n.text = text
  M.save(s)
  return true
end

---@return boolean
function M.remove(s, id)
  M.reload(s)
  local _, i = find(s, id)
  if not i then
    return false
  end
  table.remove(s.notes, i)
  M.save(s)
  return true
end

function M.set_line(s, id, line, end_line)
  M.reload(s)
  local n = find(s, id)
  if n then
    n.line, n.end_line = line, end_line
    M.save(s)
  end
end

---@param ids string[]
function M.mark_sent(s, ids)
  M.reload(s)
  local now = os.date("!%Y-%m-%dT%H:%M:%SZ")
  for _, id in ipairs(ids) do
    local n = find(s, id)
    if n then
      n.sent_at = now
    end
  end
  M.save(s)
end

function M.clear_sent(s)
  M.reload(s)
  local keep = {}
  for _, n in ipairs(s.notes) do
    if not n.sent_at then
      keep[#keep + 1] = n
    end
  end
  s.notes = keep
  M.save(s)
end

---@return RevaiNote[]
function M.for_file(s, file)
  local out = {}
  for _, n in ipairs(s.notes) do
    if n.file == file then
      out[#out + 1] = n
    end
  end
  table.sort(out, function(a, b)
    return a.line < b.line
  end)
  return out
end

--- Notes that were not sent yet, in file then line order.
---@return RevaiNote[]
function M.pending(s)
  local out = {}
  for _, n in ipairs(s.notes) do
    if not n.sent_at then
      out[#out + 1] = n
    end
  end
  table.sort(out, function(a, b)
    if a.file ~= b.file then
      return a.file < b.file
    end
    return a.line < b.line
  end)
  return out
end

--- Where the code of a note starts now: its own line, else the nearest match within 200 lines.
--- On a tie the earlier line wins. nil when the code is gone.
---@param note { line: integer, code: string[] }
---@param lines string[]
---@return integer | nil
function M.reanchor(note, lines)
  local code = note.code
  if not code or #code == 0 then
    return note.line <= #lines and note.line or nil
  end
  local function matches_at(i)
    for k, c in ipairs(code) do
      if lines[i + k - 1] ~= c then
        return false
      end
    end
    return true
  end
  if matches_at(note.line) then
    return note.line
  end
  local best, best_d
  local lo, hi = math.max(1, note.line - 200), math.min(#lines - #code + 1, note.line + 200)
  for i = lo, hi do
    if matches_at(i) then
      local d = math.abs(i - note.line)
      if not best_d or d < best_d then
        best, best_d = i, d
      end
    end
  end
  return best
end

return M
