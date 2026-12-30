-- The old text of a file: what the base has.
-- The base is `HEAD` by default. The user can pick a branch, a tag or a commit.
-- A name like `main` means the point where the work tree's branch left `main`
-- (the merge base), as a pull request shows it. Later commits on `main` do not count.
local M = {}

local state = { ref = "HEAD" }

local function git(dir, ...)
  return vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
end

--- The folder git should run in: the folder of the current file, else the cwd.
---@return string
function M.work_dir()
  local name = vim.api.nvim_buf_get_name(0)
  if name ~= "" then
    local dir = vim.fs.dirname(name)
    if vim.fn.isdirectory(dir) == 1 then
      return dir
    end
  end
  return vim.fn.getcwd()
end

--- The name the user chose, "HEAD" when none.
---@return string
function M.ref()
  return state.ref
end

--- Choose the base. nil or "" goes back to `HEAD`.
--- The name must be a commit in the repo of `dir` (default: the current file's repo).
---@param ref? string
---@param dir? string
---@return boolean ok
---@return string? err
function M.set(ref, dir)
  if ref == nil or ref == "" then
    state.ref = "HEAD"
    return true
  end
  if ref:sub(1, 1) == "-" then
    return false, ("revai review: %s is not a branch, tag or commit"):format(ref)
  end
  local found = git(dir or M.work_dir(), "rev-parse", "--verify", "--quiet", ref .. "^{commit}")
  if found.code ~= 0 then
    return false, ("revai review: no branch, tag or commit named %s here"):format(ref)
  end
  state.ref = ref
  return true
end

--- Branch, tag and remote branch names, for completion.
---@param dir? string
---@return string[]
function M.names(dir)
  local r = git(dir or M.work_dir(), "for-each-ref", "--format=%(refname:short)", "refs/heads", "refs/tags", "refs/remotes")
  return vim.split(r.stdout or "", "\n", { plain = true, trimempty = true })
end

--- What to diff against in the repo of `dir`: "HEAD", or the commit the base resolves to.
--- nil, "ref": this repo has no commit by that name.
---@param dir string
---@return string | nil
---@return string? why
function M.rev(dir)
  if state.ref == "HEAD" then
    return "HEAD"
  end
  local fork = git(dir, "merge-base", state.ref, "HEAD")
  local sha = fork.code == 0 and vim.trim(fork.stdout or "") or ""
  if sha ~= "" then
    return sha
  end
  -- No shared history (or no commit yet on HEAD): the name itself.
  local named = git(dir, "rev-parse", "--verify", "--quiet", state.ref .. "^{commit}")
  sha = named.code == 0 and vim.trim(named.stdout or "") or ""
  if sha ~= "" then
    return sha
  end
  return nil, "ref"
end

--- The lines of the file as the base has them.
--- nil, "repo": no path, or not inside a git work tree.
--- nil, "ref": the repo has no commit with the chosen name.
--- {}: the base has no version of this file (new file, or no commits yet).
---@param path string
---@return string[] | nil
---@return string? why
function M.lines(path)
  if not path or path == "" then
    return nil, "repo"
  end
  local dir, name = vim.fs.dirname(path), vim.fs.basename(path)
  if vim.fn.isdirectory(dir) == 0 then
    return nil, "repo"
  end
  local inside = git(dir, "rev-parse", "--is-inside-work-tree")
  if inside.code ~= 0 or vim.trim(inside.stdout or "") ~= "true" then
    return nil, "repo"
  end
  local rev, why = M.rev(dir)
  if not rev then
    return nil, why
  end
  local shown = git(dir, "show", rev .. ":./" .. name)
  if shown.code ~= 0 then
    return {}
  end
  local out = vim.split(shown.stdout or "", "\n", { plain = true })
  if out[#out] == "" then
    out[#out] = nil
  end
  return out
end

return M
