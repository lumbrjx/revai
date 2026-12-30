-- Code colours for old lines, from Tree-sitter.
local M = {}

-- A language with no parser can borrow the parser of a close relative. A C++ header is
-- very often plain C, and Neovim only ships the C parser.
local FALLBACK = { cpp = "c", objc = "c", objcpp = "c", cuda = "c" }

local function loadable(lang)
  local ok, loaded = pcall(vim.treesitter.language.add, lang)
  return ok and loaded ~= false and loaded ~= nil
end

--- The Tree-sitter language for a file name, or nil when there is no parser for it.
---@param path string
---@return string | nil
function M.lang_for(path)
  local ft = vim.filetype.match({ filename = path })
  if not ft then
    return nil
  end
  local lang = vim.treesitter.language.get_lang(ft) or ft
  if loadable(lang) then
    return lang
  end
  local fallback = FALLBACK[lang]
  if fallback and loadable(fallback) then
    return fallback
  end
  return nil
end

local function plain_highlighter(lines)
  return function(i)
    local l = lines[i]
    if l == nil or l == "" then
      return {}
    end
    return { { text = l } }
  end
end

--- A function that gives the coloured chunks of line `i`: `{ text, hl }[]`.
--- The chunks joined are the line. An empty line gives `{}`.
--- Without a language, or when parsing fails, a line is one chunk with no `hl`.
---@param lines string[]
---@param lang string | nil
---@return fun(i: integer): { text: string, hl: string | nil }[]
function M.highlighter(lines, lang)
  local plain = plain_highlighter(lines)
  if not lang then
    return plain
  end
  local src = table.concat(lines, "\n")
  local ok, parser = pcall(vim.treesitter.get_string_parser, src, lang)
  if not ok then
    return plain
  end
  local parsed, trees = pcall(function()
    return parser:parse()
  end)
  local query = parsed and vim.treesitter.query.get(lang, "highlights") or nil
  if not parsed or not query or not trees[1] then
    return plain
  end

  -- Captures per line: { start col, end col, group }, in the order the query gives them.
  local per_line = {}
  for id, node in query:iter_captures(trees[1]:root(), src) do
    local name = query.captures[id]
    if name:sub(1, 1) ~= "_" then
      local r1, c1, r2, c2 = node:range()
      for r = r1, r2 do
        local line = lines[r + 1]
        if line then
          local sc = (r == r1) and c1 or 0
          local ec = (r == r2) and c2 or #line
          if ec > sc then
            per_line[r + 1] = per_line[r + 1] or {}
            table.insert(per_line[r + 1], { sc, math.min(ec, #line), "@" .. name .. "." .. lang })
          end
        end
      end
    end
  end

  local cache = {}
  return function(i)
    if cache[i] then
      return cache[i]
    end
    local l = lines[i]
    if l == nil or l == "" then
      cache[i] = {}
      return cache[i]
    end
    -- A later capture on the same bytes wins.
    local by_byte = {}
    for _, c in ipairs(per_line[i] or {}) do
      for b = c[1] + 1, c[2] do
        by_byte[b] = c[3]
      end
    end
    local chunks, start = {}, 1
    for b = 2, #l + 1 do
      if b == #l + 1 or by_byte[b] ~= by_byte[start] then
        chunks[#chunks + 1] = { text = l:sub(start, b - 1), hl = by_byte[start] }
        start = b
      end
    end
    cache[i] = chunks
    return chunks
  end
end

return M
