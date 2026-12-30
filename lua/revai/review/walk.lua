-- Walk through the changed blocks of the whole workspace, file after file.
-- The workspace is the folder Neovim was opened in: its repo, and every repo one folder below it.
-- It reads `git diff -U0 <base>` of each repo every time, so the list is never out of date.
-- The base is `HEAD`, or the one chosen with `:RevaiReview base <name>`.
-- Folders muted in the scope (`:RevaiReview scope`) are skipped.
-- A file outside the folder Neovim was opened in: only the repo of that file.
local base = require("revai.review.base")
local scope = require("revai.review.scope")

local M = {}

local function real(path)
  return vim.uv.fs_realpath(path) or path
end

local function git(root, ...)
  return vim.system({ "git", "-C", root, ... }, { text = true }):wait()
end

--- The repos to walk, and the folder Neovim was opened in (nil when only one repo is walked).
---@return string[]
---@return string? workspace
local function repos()
  local cwd = scope.root()
  local name = vim.api.nvim_buf_get_name(0)
  local file = name ~= "" and real(name) or nil
  if not file or file:sub(1, #cwd + 1) == cwd .. "/" then
    return scope.repos(cwd), cwd
  end
  local top = scope.toplevel(base.work_dir())
  return top and { top } or {}, nil
end

--- Add the changed blocks of one repo to `list`.
local function repo_blocks(root, rev, list)
  local file = nil
  -- Submodules are their own repos: their changes come from their own diff.
  local diff = git(root, "-c", "core.quotepath=off", "diff", "-U0", "--no-color", "--no-ext-diff", "--ignore-submodules=all", rev)
  for _, l in ipairs(vim.split(diff.stdout or "", "\n", { plain = true })) do
    local f = l:match("^%+%+%+ b/(.-)\t?$")
    if l:match("^diff %-%-git ") then
      file = nil
    elseif f then
      file = real(root .. "/" .. f)
    elseif l:match("^%+%+%+ ") then
      file = nil -- a deleted file has nothing to open
    else
      local n = l:match("^@@ %-%d+,?%d* %+(%d+)")
      if n and file then
        list[#list + 1] = { file = file, line = math.max(tonumber(n), 1) }
      end
    end
  end
  local others = git(root, "ls-files", "--others", "--exclude-standard")
  for _, f in ipairs(vim.split(others.stdout or "", "\n", { plain = true, trimempty = true })) do
    local path = real(root .. "/" .. f)
    -- A repo of its own shows up as a folder here. Its changes come from its own diff.
    if f:sub(-1) ~= "/" and vim.fn.isdirectory(path) == 0 then
      list[#list + 1] = { file = path, line = 1 }
    end
  end
end

--- Every changed block of the workspace: `{ file, line }`, sorted by file then line.
--- A new file is one block at line 1. Muted folders are left out, unless `opts.all`.
--- nil when not inside a git repo. nil and "ref" when no repo has the base name.
--- The third value names the repos that lack the base name and were left out.
---@param opts? { all?: boolean }
---@return { file: string, line: integer }[] | nil
---@return string? why
---@return string[]? skipped
function M.list(opts)
  local paths, root = repos()
  if #paths == 0 then
    return nil
  end
  local list, skipped = {}, {}
  for _, repo in ipairs(paths) do
    local rev = base.rev(repo)
    if rev then
      repo_blocks(repo, rev, list)
    else
      skipped[#skipped + 1] = root and (repo == root and "." or repo:sub(#root + 2)) or vim.fs.basename(repo)
    end
  end
  if #skipped == #paths then
    return nil, "ref"
  end
  if root and not (opts and opts.all) then
    local muted = scope.matcher(root)
    list = vim.tbl_filter(function(b)
      return not muted(b.file)
    end, list)
  end
  table.sort(list, function(a, b)
    if a.file ~= b.file then
      return a.file < b.file
    end
    return a.line < b.line
  end)
  table.sort(skipped)
  return list, nil, #skipped > 0 and skipped or nil
end

--- Move the cursor of the neo-tree git status list (if it is open) to this file.
local function reveal_in_tree()
  for _, w in ipairs(vim.api.nvim_list_wins()) do
    local b = vim.api.nvim_win_get_buf(w)
    if vim.bo[b].filetype == "neo-tree" and vim.b[b].neo_tree_source == "git_status" then
      pcall(function()
        require("neo-tree.command").execute({ source = "git_status", action = "show", reveal = true })
      end)
      return
    end
  end
end

---@param direction "next" | "prev"
function M.go(direction)
  local list, why, skipped = M.list()
  if skipped then
    vim.notify(("revai review: no %s in %s, skipped"):format(base.ref(), table.concat(skipped, ", ")), vim.log.levels.WARN)
  end
  if why == "ref" then
    vim.notify(("revai review: %s is not a branch, tag or commit in this repo"):format(base.ref()), vim.log.levels.WARN)
    return
  end
  if not list or #list == 0 then
    vim.notify("No changed blocks", vim.log.levels.INFO)
    return
  end
  local here, line = real(vim.api.nvim_buf_get_name(0)), vim.fn.line(".")
  local target
  if direction == "next" then
    for _, b in ipairs(list) do
      if b.file > here or (b.file == here and b.line > line) then
        target = b
        break
      end
    end
    if not target then
      target = list[1]
      vim.notify("Last change: back to the first", vim.log.levels.INFO)
    end
  else
    for i = #list, 1, -1 do
      local b = list[i]
      if b.file < here or (b.file == here and b.line < line) then
        target = b
        break
      end
    end
    if not target then
      target = list[#list]
      vim.notify("First change: on to the last", vim.log.levels.INFO)
    end
  end
  if target.file ~= here then
    local ok, err = pcall(vim.cmd, "edit " .. vim.fn.fnameescape(target.file))
    if not ok then
      vim.notify(tostring(err), vim.log.levels.ERROR)
      return
    end
  end
  vim.api.nvim_win_set_cursor(0, { math.min(target.line, vim.api.nvim_buf_line_count(0)), 0 })
  vim.cmd("normal! zz")
  reveal_in_tree()
end

return M
