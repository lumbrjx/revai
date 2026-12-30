-- The story of the revai notes: what Claude says about each step of a change.
local M = {}

---@class RevaiStep
---@field file string
---@field first integer
---@field last integer
---@field why string
---@field what string | nil

local function read(path)
  local f = io.open(path, "r")
  if not f then
    return nil
  end
  local text = f:read("*a")
  f:close()
  return text
end

local function safe_id(id)
  return type(id) == "string" and id:match("^[%w_%-]+$") ~= nil
end

--- The notes file to use: the one named by `id`, or the newest in `<root>/.revai/notes/`.
--- "Newest" is by the `created` text inside the file, then by the file time.
---@param root string
---@param id? string
---@return string | nil path
---@return string | nil error
function M.find(root, id)
  local dir = root .. "/.revai/notes"
  if id ~= nil then
    if not safe_id(id) then
      return nil, "bad id"
    end
    local path = dir .. "/" .. id .. ".json"
    if vim.fn.filereadable(path) == 1 then
      return path
    end
    return nil, "no notes found"
  end
  local best, best_key
  for _, f in ipairs(vim.fn.glob(dir .. "/*.json", false, true)) do
    local created = ""
    local ok, data = pcall(vim.json.decode, read(f) or "")
    if ok and type(data) == "table" and type(data.created) == "string" then
      created = data.created
    end
    local stat = vim.uv.fs_stat(f)
    local key = created .. string.format("%020d", stat and stat.mtime.sec or 0)
    if not best_key or key > best_key then
      best, best_key = f, key
    end
  end
  if not best then
    return nil, "no notes found"
  end
  return best
end

local function whole_line_number(n)
  return type(n) == "number" and n >= 1 and n % 1 == 0
end

--- Read a notes file. Bad steps are skipped and counted.
---@param path string
---@return { id: string, title: string, why: string, steps: RevaiStep[], links: { from: integer, to: integer, why: string }[] | nil, skipped: integer } | nil
---@return string | nil error
function M.load(path)
  local text = read(path)
  if not text then
    return nil, "cannot read notes: no such file"
  end
  local ok, data = pcall(vim.json.decode, text)
  if not ok or type(data) ~= "table" then
    return nil, "cannot read notes: " .. tostring(data)
  end
  local steps, skipped = {}, 0
  if type(data.story) == "table" and vim.islist(data.story) then
    for _, st in ipairs(data.story) do
      local lines = type(st) == "table" and st.lines or nil
      if
        type(st) == "table"
        and type(st.file) == "string"
        and st.file ~= ""
        and type(st.why) == "string"
        and type(lines) == "table"
        and whole_line_number(lines[1])
        and whole_line_number(lines[2])
      then
        local a, b = lines[1], lines[2]
        if a > b then
          a, b = b, a
        end
        steps[#steps + 1] = {
          file = st.file,
          first = a,
          last = b,
          why = st.why,
          what = type(st.what) == "string" and st.what or nil,
        }
      else
        skipped = skipped + 1
      end
    end
  end
  -- Which step affects which, for the story map. Step numbers count from 1, as the walk shows them.
  -- nil: the notes have no list (the map shows the steps in story order). An empty list means "no links".
  -- A bad link is left out. When steps were skipped the numbers no longer match, so the list is not used.
  local links
  if skipped == 0 and type(data.links) == "table" and vim.islist(data.links) then
    links = {}
    for _, l in ipairs(data.links) do
      if type(l) == "table" and whole_line_number(l.from) and whole_line_number(l.to) then
        links[#links + 1] = { from = l.from, to = l.to, why = type(l.why) == "string" and l.why or "" }
      end
    end
  end
  return {
    id = vim.fn.fnamemodify(path, ":t:r"),
    title = type(data.title) == "string" and data.title or "",
    why = type(data.why) == "string" and data.why or "",
    steps = steps,
    links = links,
    skipped = skipped,
  }
end

local function state_path(root, id)
  return root .. "/.revai/review/story-" .. id .. ".json"
end

--- The saved state of a walk: `{ reviewed = { [index] = true }, at = integer | nil }`.
--- `at` is the step the owner was on. A missing or bad value gives nil.
---@param root string
---@param id string
---@return { reviewed: table<integer, boolean>, at: integer | nil }
function M.state(root, id)
  local out = { reviewed = {}, at = nil }
  if not safe_id(id) then
    return out
  end
  local ok, data = pcall(vim.json.decode, read(state_path(root, id)) or "")
  if ok and type(data) == "table" then
    if type(data.reviewed) == "table" then
      for _, i in ipairs(data.reviewed) do
        if type(i) == "number" then
          out.reviewed[i] = true
        end
      end
    end
    if whole_line_number(data.at) then
      out.at = data.at
    end
  end
  return out
end

--- The steps the owner marked as reviewed: `{ [index] = true }`.
---@param root string
---@param id string
---@return table<integer, boolean>
function M.reviewed(root, id)
  return M.state(root, id).reviewed
end

--- Write the state: a temp file first, then a rename over the real file.
local function save(root, id, st)
  local list = {}
  for i in pairs(st.reviewed) do
    list[#list + 1] = i
  end
  table.sort(list)
  local path = state_path(root, id)
  vim.fn.mkdir(vim.fs.dirname(path), "p")
  local tmp = path .. ".tmp"
  local f = io.open(tmp, "w")
  if not f then
    return false
  end
  f:write(vim.json.encode({ reviewed = list, at = st.at }))
  f:close()
  return os.rename(tmp, path) == true
end

--- Mark a step as reviewed (or not). The saved position stays.
---@return boolean
function M.set_reviewed(root, id, index, value)
  if not safe_id(id) then
    return false
  end
  local st = M.state(root, id)
  st.reviewed[index] = value and true or nil
  return save(root, id, st)
end

--- Save the step the owner is on. The reviewed steps stay.
---@return boolean
function M.set_position(root, id, at)
  if not safe_id(id) or not whole_line_number(at) then
    return false
  end
  local st = M.state(root, id)
  st.at = at
  return save(root, id, st)
end

return M
