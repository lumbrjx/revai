-- Review scope: which repos the walk covers, and which folders the owner muted.
-- The walk covers every repo under the folder Neovim was opened in.
-- A muted folder is skipped by the walk. The list is saved in
-- `<folder>/.revai/review/scope.json` and is kept out of git status.
local store = require("revai.notes.store")

local M = {}

local function real(p)
  return vim.uv.fs_realpath(p) or p
end

--- The folder Neovim was opened in.
---@return string
function M.root()
  return real(vim.fn.getcwd())
end

--- The top folder of the git repo that holds `dir`. nil when there is none.
---@param dir string
---@return string | nil
function M.toplevel(dir)
  local r = vim.system({ "git", "-C", dir, "rev-parse", "--show-toplevel" }, { text = true }):wait()
  if r.code ~= 0 then
    return nil
  end
  local top = vim.trim(r.stdout or "")
  return top ~= "" and real(top) or nil
end

--- The repos to walk: the repo that holds `root`, and every repo one folder below it
--- (a submodule, or a repo the big repo does not know). Sorted.
---@param root string
---@return string[]
function M.repos(root)
  local seen, out = {}, {}
  local function add(p)
    if not seen[p] then
      seen[p] = true
      out[#out + 1] = p
    end
  end
  local top = M.toplevel(root)
  if top then
    add(top)
  end
  local handle = vim.uv.fs_scandir(root)
  while handle do
    local name, kind = vim.uv.fs_scandir_next(handle)
    if not name then
      break
    end
    if name:sub(1, 1) ~= "." and (kind == "directory" or kind == "link") and vim.uv.fs_stat(root .. "/" .. name .. "/.git") then
      add(real(root .. "/" .. name))
    end
  end
  table.sort(out)
  return out
end

local function file_of(root)
  return root .. "/.revai/review/scope.json"
end

local function clean(p)
  return (p:gsub("^%./", ""):gsub("^/+", ""):gsub("/+$", ""))
end

--- The muted paths, relative to `root`, sorted. A broken file is kept as `scope.json.bad-<time>`.
---@param root? string
---@return string[]
function M.muted(root)
  root = root or M.root()
  local file = file_of(root)
  local f = io.open(file, "r")
  if not f then
    return {}
  end
  local text = f:read("*a")
  f:close()
  local ok, data = pcall(vim.json.decode, text)
  if not (ok and type(data) == "table" and type(data.muted) == "table") then
    local bad = file .. ".bad-" .. os.time()
    os.rename(file, bad)
    vim.notify("revai scope: the scope file was broken, kept as " .. bad, vim.log.levels.WARN)
    return {}
  end
  local seen, out = {}, {}
  for _, p in ipairs(data.muted) do
    p = type(p) == "string" and clean(p) or ""
    if p ~= "" and not seen[p] then
      seen[p] = true
      out[#out + 1] = p
    end
  end
  table.sort(out)
  return out
end

--- Put the number of muted paths in `vim.g.revai_review_muted` (nil when none), for the status line.
---@param root? string
function M.refresh_status(root)
  local n = #M.muted(root)
  vim.g.revai_review_muted = n > 0 and n or nil
end

--- Mute or unmute a path (relative to the folder Neovim was opened in) and save.
---@param root string
---@param rel string
---@param on boolean
function M.set_muted(root, rel, on)
  rel = clean(rel)
  if rel == "" then
    return
  end
  local set = {}
  for _, p in ipairs(M.muted(root)) do
    set[p] = true
  end
  set[rel] = on and true or nil
  local out = vim.tbl_keys(set)
  table.sort(out)
  local file = file_of(root)
  vim.fn.mkdir(vim.fs.dirname(file), "p")
  local tmp = file .. ".tmp"
  local f = assert(io.open(tmp, "w"))
  f:write(vim.json.encode({ version = 1, muted = out }))
  f:close()
  assert(os.rename(tmp, file))
  store.ensure_excluded(root)
  vim.g.revai_review_muted = #out > 0 and #out or nil
end

--- A function that says whether an absolute path is muted. Reads the file once.
---@param root string
---@return fun(path: string): boolean
function M.matcher(root)
  local muted = M.muted(root)
  return function(path)
    if path:sub(1, #root + 1) ~= root .. "/" then
      return false
    end
    local rel = path:sub(#root + 2)
    for _, m in ipairs(muted) do
      if rel == m or vim.startswith(rel, m .. "/") then
        return true
      end
    end
    return false
  end
end

---@param root string
---@param path string
---@return boolean
function M.is_muted(root, path)
  return M.matcher(root)(path)
end

---@class RevaiScopeEntry
---@field path string a folder or file, relative to the folder Neovim was opened in
---@field files integer how many changed files are under it
---@field muted boolean

--- The lines of the picker: the first folder of each changed file, and every muted path.
---@param root string
---@param list { file: string, line: integer }[] the changed blocks, muted or not
---@return RevaiScopeEntry[]
function M.entries(root, list)
  local files_of, paths = {}, {}
  for _, b in ipairs(list) do
    if b.file:sub(1, #root + 1) == root .. "/" then
      local rel = b.file:sub(#root + 2)
      files_of[rel] = true
      paths[rel:match("^[^/]+")] = true
    end
  end
  local muted = M.matcher(root)
  for _, m in ipairs(M.muted(root)) do
    paths[m] = true
  end
  local out = {}
  for path in pairs(paths) do
    local n = 0
    for rel in pairs(files_of) do
      if rel == path or vim.startswith(rel, path .. "/") then
        n = n + 1
      end
    end
    out[#out + 1] = { path = path, files = n, muted = muted(root .. "/" .. path) }
  end
  table.sort(out, function(a, b)
    return a.path < b.path
  end)
  return out
end

return M
