-- Reads the links of the story as a tree: parents, children, roots and layers.
-- A link `from -> to` means: the step `from` affects the step `to`. Steps count from 1.
-- Pure. Ported from src/storymap/layout.rs.
local M = {}

local function reaches(adj, src, dst)
  local seen, stack = {}, { src }
  while #stack > 0 do
    local at = table.remove(stack)
    if at == dst then
      return true
    end
    if not seen[at] then
      seen[at] = true
      for _, x in ipairs(adj[at]) do
        if not seen[x] then
          stack[#stack + 1] = x
        end
      end
    end
  end
  return false
end

---@class RevaiEdge
---@field from integer
---@field to integer
---@field why string

--- Layout of `n` steps. Links to missing steps and links from a step to itself are ignored,
--- repeated pairs become one (reasons joined by `; `), and links are taken in step order:
--- one that would close a cycle is dropped. `layer` counts from 1 (roots are on layer 1).
---@param n integer
---@param links { from: integer, to: integer, why: string }[]
function M.analyze(n, links)
  local merged, keys = {}, {}
  for _, l in ipairs(links) do
    if l.from >= 1 and l.from <= n and l.to >= 1 and l.to <= n and l.from ~= l.to then
      local k = l.from * 1000003 + l.to
      if not merged[k] then
        merged[k] = { from = l.from, to = l.to, why = "" }
        keys[#keys + 1] = k
      end
      local m = merged[k]
      if l.why ~= "" then
        m.why = m.why ~= "" and (m.why .. "; " .. l.why) or l.why
      end
    end
  end
  table.sort(keys)
  local adj = {}
  for i = 1, n do
    adj[i] = {}
  end
  local edges = {}
  for _, k in ipairs(keys) do
    local m = merged[k]
    if not reaches(adj, m.to, m.from) then
      table.insert(adj[m.from], m.to)
      edges[#edges + 1] = { from = m.from, to = m.to, why = m.why }
    end
  end
  local incoming, parent, extra, children, roots = {}, {}, {}, {}, {}
  for i = 1, n do
    incoming[i], extra[i], children[i] = {}, {}, {}
  end
  for i, e in ipairs(edges) do
    table.insert(incoming[e.to], i)
  end
  for step = 1, n do
    local ins = incoming[step]
    if #ins > 0 then
      local par = edges[ins[1]].from
      parent[step] = par
      table.insert(children[par], step)
      for j = 2, #ins do
        extra[step][#extra[step] + 1] = ins[j]
      end
    else
      roots[#roots + 1] = step
    end
  end
  local layer = {}
  local function depth(i)
    if layer[i] then
      return layer[i]
    end
    local d = 1
    for _, e in ipairs(incoming[i]) do
      d = math.max(d, depth(edges[e].from) + 1)
    end
    layer[i] = d
    return d
  end
  for i = 1, n do
    depth(i)
  end
  return { edges = edges, parent = parent, extra = extra, children = children, roots = roots, layer = layer, incoming = incoming }
end

return M
