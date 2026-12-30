-- The story map: the steps of the story as a tree, or as boxes joined by lines.
-- Pure: text lines and colour spans in, no drawing here. Ported from src/storymap/.
--
-- A step is `{ path, first, last, text }`. A link `{ from, to, why }` means step `from` affects
-- step `to` (steps count from 1). `marks[i]` is "later", "now" or "done".
-- A map is `{ lines, spans, row_step, regions }`:
--   lines     the text, row 1 first
--   spans     `{ row, start, end, kind }` in display columns from 0 (`end` not included),
--             kind is "now", "done", "link" or "link_now"
--   row_step  the step each row belongs to (false for none)
--   regions   `{ row, start, end, step }`: the cells of one step on one row
local M = {}

M.GLYPH = require("revai.story.map.tree").GLYPH
M.analyze = require("revai.story.map.layout").analyze

function M.tree(steps, links, marks, width)
  return require("revai.story.map.tree").tree(steps, links, marks, width)
end

--- The boxed graph, when it fits `width` columns and `height` rows (0: no limit). Else nil.
function M.graph(steps, links, marks, width, height)
  return require("revai.story.map.graph").graph(steps, links, marks, width, height)
end

--- The graph when it fits, else the tree.
function M.render(steps, links, marks, width, height)
  return M.graph(steps, links, marks, width, height) or M.tree(steps, links, marks, width)
end

--- The links of a story: the agent's list when it wrote one, else a chain in story order.
---@param n integer number of steps
---@param given { from: integer, to: integer, why: string }[] | nil
---@param whys string[] the `why` of each step (for the chain)
---@return { from: integer, to: integer, why: string }[] links
---@return boolean from_agent
function M.resolve_links(n, given, whys)
  if given == nil then
    local chain = {}
    for i = 2, n do
      chain[#chain + 1] = { from = i - 1, to = i, why = whys[i] or "" }
    end
    return chain, false
  end
  return given, true
end

return M
