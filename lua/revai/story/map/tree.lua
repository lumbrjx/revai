-- The story as a tree: each step under the step that affects it. Pure.
-- Ported from src/storymap/tree.rs. Rows count from 1, columns from 0.
local layout = require("revai.story.map.layout")
local text = require("revai.story.map.text")

local dw, clean, fit, hang, wrap, wrap_path = text.dw, text.clean, text.fit, text.hang, text.wrap, text.wrap_path

local M = {}

-- "now_done": the current step, and it is reviewed too.
M.GLYPH = { later = "○", now = "▶", done = "✓", now_done = "▶✓" }

--- Is this mark the current step?
function M.is_now(m)
  return m == "now" or m == "now_done"
end

--- The colour kind of a mark: "now", "done" or nil.
function M.kind_of(m)
  if M.is_now(m) then
    return "now"
  end
  return m == "done" and "done" or nil
end

--- "line 3" or "lines 3 to 9".
function M.lines_label(first, last)
  if first == last then
    return ("line %d"):format(first)
  end
  return ("lines %d to %d"):format(first, last)
end

---@param steps { path: string, first: integer, last: integer, text: string }[]
---@param links { from: integer, to: integer, why: string }[]
---@param marks string[] "later" | "now" | "done" for each step
---@param width integer
function M.tree(steps, links, marks, width)
  local a = layout.analyze(#steps, links)
  local map = { lines = {}, spans = {}, row_step = {}, regions = {} }
  local function mark(i)
    return marks[i] or "later"
  end

  local function emit(line, step, branch)
    local row = #map.lines + 1
    local total = dw(line)
    local m = mark(step)
    if M.kind_of(m) then
      map.spans[#map.spans + 1] = { row = row, start = 0, ["end"] = total, kind = M.kind_of(m) }
    end
    if branch > 0 then
      local hot = M.is_now(m) or (a.parent[step] ~= nil and M.is_now(mark(a.parent[step])))
      map.spans[#map.spans + 1] = { row = row, start = 0, ["end"] = math.min(branch, total), kind = hot and "link_now" or "link" }
    end
    map.regions[#map.regions + 1] = { row = row, start = 0, ["end"] = total, step = step }
    map.lines[row] = line
    map.row_step[row] = step
  end

  local function walk(step, prefix, last, depth)
    local connector = depth == 0 and "" or (last and "└─ " or "├─ ")
    local lead = prefix .. connector
    local head = ("%s %d  "):format(M.GLYPH[mark(step)], step)
    local room = math.max(width - (dw(lead) + dw(head)), 4)
    -- The whole file name shows: when it is too long it goes on over more lines, after a slash.
    local path_lines = wrap_path(clean(steps[step].path), room)
    emit(lead .. head .. path_lines[1], step, dw(lead))

    local child_prefix = prefix .. (depth == 0 and "" or (last and "   " or "│  "))
    -- a long chain would stair-step off the window: past this depth it stops moving right
    if dw(child_prefix) + 3 > math.max(width - 24, 0) then
      child_prefix = prefix
    end
    local kids = a.children[step]
    local branch = child_prefix .. (#kids == 0 and " " or "│")
    local body_lead = branch .. "    "
    local room_body = math.max(width - dw(body_lead), 1)

    local body = {}
    for k = 2, #path_lines do
      body[#body + 1] = path_lines[k]
    end
    if a.parent[step] then
      for _, e in ipairs(a.incoming[step]) do
        local edge = a.edges[e]
        if edge.from == a.parent[step] and edge.why ~= "" then
          vim.list_extend(body, hang("↳ ", edge.why, room_body))
        end
      end
    end
    for _, e in ipairs(a.extra[step]) do
      local edge = a.edges[e]
      local t = edge.why == "" and ("also from %d"):format(edge.from) or ("also from %d: %s"):format(edge.from, edge.why)
      vim.list_extend(body, hang("↳ ", t, room_body))
    end
    vim.list_extend(body, wrap(M.lines_label(steps[step].first, steps[step].last), room_body))
    if steps[step].text:match("%S") then
      vim.list_extend(body, wrap(steps[step].text, room_body))
    end
    for _, l in ipairs(body) do
      emit(body_lead .. l, step, dw(branch))
    end
    for i, kid in ipairs(kids) do
      walk(kid, child_prefix, i == #kids, depth + 1)
    end
  end

  for _, root in ipairs(a.roots) do
    walk(root, "", true, 0)
  end

  -- no control characters, and no line wider than the window
  for i = 1, #map.lines do
    local line = clean(map.lines[i])
    if dw(line) > width then
      line = fit(line, width)
    end
    local total = dw(line)
    map.lines[i] = line
    for _, sp in ipairs(map.spans) do
      if sp.row == i then
        sp["end"] = math.min(sp["end"], total)
        sp.start = math.min(sp.start, sp["end"])
      end
    end
  end
  map.spans = vim.tbl_filter(function(s)
    return s.start < s["end"]
  end, map.spans)
  for _, r in ipairs(map.regions) do
    r["end"] = math.min(r["end"], dw(map.lines[r.row]))
  end
  return map
end

return M
