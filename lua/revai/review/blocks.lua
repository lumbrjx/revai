-- Blocks: the changed places of a file, from the old and the new lines.
local words = require("revai.review.words")

local M = {}

---@class RevaiBlock
---@field id integer
---@field kind "added"|"removed"|"format"|"edit"|"replace"
---@field old_start integer first old line (1 based)
---@field old string[]
---@field new_start integer first new row (1 based). For "removed": the row the old rows sit above.
---@field new string[]
---@field new_end integer last new row. For "removed": new_start - 1.

local function join(lines)
  if #lines == 0 then
    return ""
  end
  return table.concat(lines, "\n") .. "\n"
end

local function all_tokens(lines)
  local out = {}
  for _, l in ipairs(lines) do
    for _, t in ipairs(words.tokenize(l)) do
      out[#out + 1] = t.text
    end
  end
  return out
end

--- What kind of change is this pair of old and new lines?
---@param old string[]
---@param new string[]
---@param threshold? number share of words that must stay for an "edit" (default 0.5)
---@return string
function M.classify(old, new, threshold)
  if #old == 0 then
    return "added"
  end
  if #new == 0 then
    return "removed"
  end
  local a, b = all_tokens(old), all_tokens(new)
  if vim.deep_equal(a, b) then
    return "format"
  end
  if words.similarity(a, b) >= (threshold or 0.5) then
    return "edit"
  end
  return "replace"
end

--- The blocks that turn `old` into `new`.
---@param old string[]
---@param new string[]
---@param opts? { threshold?: number }
---@return RevaiBlock[]
function M.compute(old, new, opts)
  local threshold = opts and opts.threshold
  local idx = vim.diff(join(old), join(new), { result_type = "indices" })
  local out = {}
  for i, h in ipairs(idx) do
    local sa, ca, sb, cb = h[1], h[2], h[3], h[4]
    local old_start = ca == 0 and sa + 1 or sa
    local new_start = cb == 0 and sb + 1 or sb
    local o, n = {}, {}
    for k = 0, ca - 1 do
      o[#o + 1] = old[old_start + k]
    end
    for k = 0, cb - 1 do
      n[#n + 1] = new[new_start + k]
    end
    out[i] = {
      id = i,
      kind = M.classify(o, n, threshold),
      old_start = old_start,
      old = o,
      new_start = new_start,
      new = n,
      new_end = new_start + cb - 1,
    }
  end
  return out
end

local function tokens_with_rows(lines)
  local out = {}
  for r, l in ipairs(lines) do
    for _, t in ipairs(words.tokenize(l)) do
      out[#out + 1] = { text = t.text, row = r, scol = t.scol, ecol = t.ecol }
    end
  end
  return out
end

--- Group tokens of one row into one span: first start to last end.
local function spans_by_row(toks)
  local rows, order = {}, {}
  for _, t in ipairs(toks) do
    local s = rows[t.row]
    if not s then
      s = { row = t.row, scol = t.scol, ecol = t.ecol }
      rows[t.row] = s
      order[#order + 1] = s
    else
      s.scol = math.min(s.scol, t.scol)
      s.ecol = math.max(s.ecol, t.ecol)
    end
  end
  return order
end

--- Which words were inserted (marks on the new rows) and which were deleted
--- (text, and where in the new rows it used to be). `row` is the index in `block.new`.
---@param block { old: string[], new: string[] }
---@return { ins: { row: integer, scol: integer, ecol: integer }[], del: { row: integer, col: integer, text: string }[] }
function M.word_marks(block)
  local old_t, new_t = tokens_with_rows(block.old), tokens_with_rows(block.new)
  local a, b = {}, {}
  for i, t in ipairs(old_t) do
    a[i] = t.text
  end
  for i, t in ipairs(new_t) do
    b[i] = t.text
  end
  local marks = { ins = {}, del = {} }
  local ops = words.diff(a, b)
  if not ops then
    return marks
  end
  local last_new
  local i = 1
  while i <= #ops do
    if ops[i].op == "eq" then
      last_new = ops[i].bi
      i = i + 1
    else
      local dels, inss = {}, {}
      local j = i
      while j <= #ops and ops[j].op ~= "eq" do
        if ops[j].op == "del" then
          dels[#dels + 1] = old_t[ops[j].ai]
        else
          inss[#inss + 1] = new_t[ops[j].bi]
        end
        j = j + 1
      end
      for _, s in ipairs(spans_by_row(inss)) do
        marks.ins[#marks.ins + 1] = { row = s.row, scol = s.scol, ecol = s.ecol }
      end
      if #dels > 0 then
        local row, col
        if #inss > 0 then
          row, col = inss[1].row, inss[1].scol
        elseif j <= #ops then
          local nt = new_t[ops[j].bi]
          row, col = nt.row, nt.scol
        elseif last_new and new_t[last_new] then
          row, col = new_t[last_new].row, new_t[last_new].ecol
        else
          row, col = 1, 0
        end
        local parts = {}
        for _, s in ipairs(spans_by_row(dels)) do
          parts[#parts + 1] = block.old[s.row]:sub(s.scol + 1, s.ecol)
        end
        marks.del[#marks.del + 1] = { row = row, col = col, text = table.concat(parts, " ") }
      end
      i = j
    end
  end
  return marks
end

--- The block that holds a row. A "removed" block is current on the row below its old rows.
---@param blocks RevaiBlock[]
---@param row integer
---@return RevaiBlock | nil
function M.current(blocks, row)
  for _, b in ipairs(blocks) do
    if b.kind == "removed" then
      if row == b.new_start then
        return b
      end
    elseif row >= b.new_start and row <= b.new_end then
      return b
    end
  end
  return nil
end

return M
