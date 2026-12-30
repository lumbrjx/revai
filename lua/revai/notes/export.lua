-- The notes as a Markdown file that Claude can read.
local M = {}

--- A fence of backticks that is longer than any run of backticks in the text.
local function fence_for(text)
  local longest = 0
  for run in text:gmatch("`+") do
    longest = math.max(longest, #run)
  end
  return string.rep("`", math.max(3, longest + 1))
end

---@param notes RevaiNote[]
---@return string
function M.markdown(notes)
  local out = {
    "# Review notes",
    "",
    "Please fix each note below. Each note has the file and line, the code, and what I want.",
  }
  for i, n in ipairs(notes) do
    local where = n.end_line > n.line and ("%s:%d-%d"):format(n.file, n.line, n.end_line) or ("%s:%d"):format(n.file, n.line)
    local fence = fence_for(table.concat(n.code, "\n") .. "\n" .. n.text)
    local lang = vim.filetype.match({ filename = n.file }) or ""
    out[#out + 1] = ""
    out[#out + 1] = ("## %d. %s"):format(i, where)
    out[#out + 1] = ""
    out[#out + 1] = fence .. lang
    for _, l in ipairs(n.code) do
      out[#out + 1] = l
    end
    out[#out + 1] = fence
    out[#out + 1] = ""
    out[#out + 1] = n.text
  end
  return table.concat(out, "\n") .. "\n"
end

--- Write `<root>/.revai/review.md` (a temp file first, then a rename). Returns the path.
---@param root string
---@param notes RevaiNote[]
---@return string
function M.write(root, notes)
  local path = root .. "/.revai/review.md"
  vim.fn.mkdir(root .. "/.revai", "p")
  local tmp = path .. ".tmp"
  local f = assert(io.open(tmp, "w"))
  f:write(M.markdown(notes))
  f:close()
  assert(os.rename(tmp, path))
  return path
end

return M
