-- Words of a line, and a word level diff. No Neovim state here.
local M = {}

local MAX_PAIRS = 250000

--- Split a line into words. A word is a run of letters, digits, `_` and
--- non ASCII bytes, or one other non space byte. Columns are 0 based bytes,
--- `ecol` is exclusive.
---@param line string
---@return { text: string, scol: integer, ecol: integer }[]
function M.tokenize(line)
  local out, i, n = {}, 1, #line
  while i <= n do
    local c = line:sub(i, i)
    if c:match("%s") then
      i = i + 1
    elseif c:match("[%w_\128-\255]") then
      local s, e = line:find("^[%w_\128-\255]+", i)
      out[#out + 1] = { text = line:sub(s, e), scol = s - 1, ecol = e }
      i = e + 1
    else
      out[#out + 1] = { text = c, scol = i - 1, ecol = i }
      i = i + 1
    end
  end
  return out
end

--- Longest common subsequence diff of two word lists.
--- For each change the `del` ops come before the `ins` ops.
--- Returns nil when the lists are too big to compare.
---@param a string[]
---@param b string[]
---@return { op: "eq"|"del"|"ins", ai: integer?, bi: integer? }[] | nil
function M.diff(a, b)
  local n, m = #a, #b
  if n * m > MAX_PAIRS then
    return nil
  end
  local t = {}
  for i = 0, n do
    t[i] = {}
  end
  for i = n, 0, -1 do
    for j = m, 0, -1 do
      if i == n or j == m then
        t[i][j] = 0
      elseif a[i + 1] == b[j + 1] then
        t[i][j] = t[i + 1][j + 1] + 1
      else
        t[i][j] = math.max(t[i + 1][j], t[i][j + 1])
      end
    end
  end
  local ops, i, j = {}, 0, 0
  while i < n or j < m do
    if i < n and j < m and a[i + 1] == b[j + 1] then
      ops[#ops + 1] = { op = "eq", ai = i + 1, bi = j + 1 }
      i, j = i + 1, j + 1
    elseif i < n and (j == m or t[i + 1][j] >= t[i][j + 1]) then
      ops[#ops + 1] = { op = "del", ai = i + 1 }
      i = i + 1
    else
      ops[#ops + 1] = { op = "ins", bi = j + 1 }
      j = j + 1
    end
  end
  return ops
end

--- 2 * shared words / all words. 1 when both lists are empty.
---@param a string[]
---@param b string[]
---@return number
function M.similarity(a, b)
  if #a == 0 and #b == 0 then
    return 1
  end
  local ops = M.diff(a, b)
  if not ops then
    return 0
  end
  local eq = 0
  for _, o in ipairs(ops) do
    if o.op == "eq" then
      eq = eq + 1
    end
  end
  return 2 * eq / (#a + #b)
end

return M
