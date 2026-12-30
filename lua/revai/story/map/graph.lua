-- The story as boxes joined by lines: the step that affects above, the step affected below.
-- Pure: text lines and colour spans. Gives nil when it cannot draw an honest picture.
-- Ported from src/storymap/graph.rs. Steps count from 1, rows from 1, columns from 0.
local layout = require("revai.story.map.layout")
local text = require("revai.story.map.text")
local tree = require("revai.story.map.tree")

local dw, clean, fit, hang, wrap, wrap_path = text.dw, text.clean, text.fit, text.hang, text.wrap, text.wrap_path
local GLYPH, lines_label, is_now, kind_of = tree.GLYPH, tree.lines_label, tree.is_now, tree.kind_of

local M = {}

local GAP = 3 -- columns between boxes
local MAX_INNER = 26 -- text width inside a box, shrinking to MIN_INNER by 2
local MIN_INNER = 16
local MAX_LINES = 6
local MAX_LANES = 4
local N, E, S, W = 1, 2, 4, 8
local K = 100000 -- a group is `kind * K + step`: a fan-out is 0 * K + from, a merge is 1 * K + to

local function glyph_of(b)
  if b == N or b == S or b == N + S then
    return "│"
  elseif b == E or b == W or b == E + W then
    return "─"
  elseif b == S + E then
    return "┌"
  elseif b == S + W then
    return "┐"
  elseif b == N + E then
    return "└"
  elseif b == N + W then
    return "┘"
  elseif b == N + S + E then
    return "├"
  elseif b == N + S + W then
    return "┤"
  elseif b == E + W + S then
    return "┬"
  elseif b == E + W + N then
    return "┴"
  end
  return "┼"
end

local function sorted_keys(t)
  local keys = {}
  for k in pairs(t) do
    keys[#keys + 1] = k
  end
  table.sort(keys)
  return keys
end

local function box_lines(steps, marks, i, inner)
  local lead = ("%s %d  "):format(GLYPH[marks[i] or "later"], i)
  local room = math.max(inner - dw(lead), 4)
  -- The whole file name shows: when it is too long it goes on over more lines, after a slash.
  local lines = {}
  local pad = string.rep(" ", dw(lead))
  for k, piece in ipairs(wrap_path(clean(steps[i].path), room)) do
    lines[k] = (k == 1 and lead or pad) .. piece
  end
  local path_rows = #lines
  vim.list_extend(lines, wrap(lines_label(steps[i].first, steps[i].last), inner))
  if steps[i].text:match("%S") then
    vim.list_extend(lines, wrap(clean(steps[i].text), inner))
  end
  -- Only the text is cut when the box gets too tall, never the file name.
  local limit = math.max(MAX_LINES, path_rows + 2)
  if #lines > limit then
    for j = #lines, limit + 1, -1 do
      lines[j] = nil
    end
    lines[limit] = fit(lines[limit] .. " ...", inner)
  end
  return lines
end

---@param steps { path: string, first: integer, last: integer, text: string }[]
---@param links { from: integer, to: integer, why: string }[]
---@param marks string[]
---@param width integer
---@param height integer 0 means no limit
---@return table | nil
function M.graph(steps, links, marks, width, height)
  local n = #steps
  if n == 0 then
    return nil
  end
  local a = layout.analyze(n, links)
  local function mark(i)
    return marks[i] or "later"
  end

  -- room for the lanes that long links run down, at the right edge
  local long = 0
  for _, e in ipairs(a.edges) do
    if a.layer[e.to] > a.layer[e.from] + 1 then
      long = long + 1
    end
  end
  local lanes = math.min(long, MAX_LANES)
  local area_w = width - (lanes > 0 and (2 * lanes + 1) or 0)
  if area_w < 20 then
    return nil
  end

  local max_layer = 0
  for i = 1, n do
    max_layer = math.max(max_layer, a.layer[i])
  end
  local layers = {}
  for l = 1, max_layer do
    layers[l] = {}
  end
  for i = 1, n do
    table.insert(layers[a.layer[i]], i)
  end

  -- the widest boxes that let every layer fit
  local boxes
  local inner = MAX_INNER
  while true do
    local trial = {}
    for i = 1, n do
      local lines = box_lines(steps, marks, i, inner)
      trial[i] = { lines = lines, w = inner + 4, h = #lines + 2, inner = inner }
    end
    local fits = true
    for _, ids in ipairs(layers) do
      local sum = GAP * (#ids - 1)
      for _, i in ipairs(ids) do
        sum = sum + trial[i].w
      end
      if sum > area_w then
        fits = false
        break
      end
    end
    if fits then
      boxes = trial
      break
    end
    if inner <= MIN_INNER then
      break
    end
    inner = inner - 2
  end
  if not boxes then
    return nil
  end

  -- x of every box: roots centred, the rest under the middle of the steps that affect them
  local x, cx = {}, {}
  for l, ids in ipairs(layers) do
    local xs = {}
    if l == 1 then
      local total = GAP * (#ids - 1)
      for _, i in ipairs(ids) do
        total = total + boxes[i].w
      end
      local at = math.floor((area_w - total) / 2)
      for _, i in ipairs(ids) do
        xs[#xs + 1] = at
        at = at + boxes[i].w + GAP
      end
    else
      local prev_right
      for _, i in ipairs(ids) do
        local sum, count = 0, 0
        for _, e in ipairs(a.incoming[i]) do
          sum = sum + cx[a.edges[e].from]
          count = count + 1
        end
        local mean = math.floor(sum / count + 0.5)
        local xi = math.max(mean - math.floor(boxes[i].w / 2), 0)
        if prev_right then
          xi = math.max(xi, prev_right + GAP)
        end
        xs[#xs + 1] = xi
        prev_right = xi + boxes[i].w
      end
    end
    for k = #ids, 1, -1 do
      local limit = (k == #ids and area_w or (xs[k + 1] - GAP)) - boxes[ids[k]].w
      if xs[k] > limit then
        xs[k] = limit
      end
    end
    for k, i in ipairs(ids) do
      x[i] = xs[k]
      cx[i] = xs[k] + math.floor(boxes[i].w / 2)
    end
  end
  for i = 1, n do
    if x[i] < 0 then
      return nil
    end
  end

  -- groups: a step with several links out draws them as one fan-out, every other link is
  -- drawn with the links that end in the same step, as one merge
  local outdeg = {}
  for i = 1, n do
    outdeg[i] = 0
  end
  for _, e in ipairs(a.edges) do
    outdeg[e.from] = outdeg[e.from] + 1
  end
  local function group_of(e)
    return outdeg[e.from] >= 2 and e.from or (K + e.to)
  end

  -- ports: the columns where a group leaves the bottom of a box and enters its top
  local port_out, port_in = {}, {}
  for i = 1, n do
    port_out[i], port_in[i] = {}, {}
  end
  for side = 0, 1 do
    for step = 1, n do
      local by_group = {}
      for _, e in ipairs(a.edges) do
        if side == 0 and e.from == step then
          local g = group_of(e)
          by_group[g] = by_group[g] or {}
          table.insert(by_group[g], cx[e.to])
        end
        if side == 1 and e.to == step then
          local g = group_of(e)
          by_group[g] = by_group[g] or {}
          table.insert(by_group[g], cx[e.from])
        end
      end
      local list = {}
      for g, v in pairs(by_group) do
        local s = 0
        for _, c in ipairs(v) do
          s = s + c
        end
        list[#list + 1] = { mean = s / #v, g = g }
      end
      if #list > 0 then
        table.sort(list, function(p, q)
          if p.mean ~= q.mean then
            return p.mean < q.mean
          end
          return p.g < q.g
        end)
        local k = #list
        local lo, hi = x[step] + 2, x[step] + boxes[step].w - 3
        local spacing = k > 1 and math.min(10, math.floor((hi - lo) / (k - 1))) or 0
        if k > 1 and spacing < 1 then
          return nil
        end
        local span = spacing * (k - 1)
        local first = math.max(math.min(cx[step] - math.floor(span / 2), hi - span), lo)
        local target = side == 0 and port_out[step] or port_in[step]
        for idx, it in ipairs(list) do
          target[it.g] = first + spacing * (idx - 1)
        end
      end
    end
  end

  -- a column used to leave a box must not also be used to enter the box below it for another
  -- group, or the two lines would run along each other: the arrival column moves aside
  for l = 1, max_layer - 1 do
    local leaving = {}
    for _, i in ipairs(layers[l]) do
      for _, g in ipairs(sorted_keys(port_out[i])) do
        leaving[port_out[i][g]] = g
      end
    end
    for _, i in ipairs(layers[l + 1]) do
      local lo, hi = x[i] + 2, x[i] + boxes[i].w - 3
      for _, g in ipairs(sorted_keys(port_in[i])) do
        local col = port_in[i][g]
        if leaving[col] ~= nil and leaving[col] ~= g then
          local function free(c, gap)
            if c < lo or c > hi then
              return false
            end
            for lc, lg in pairs(leaving) do
              if lg ~= g and math.abs(lc - c) < gap then
                return false
              end
            end
            for og, oc in pairs(port_in[i]) do
              if og ~= g and math.abs(oc - c) < gap then
                return false
              end
            end
            return true
          end
          local moved
          for _, gap in ipairs({ 2, 1 }) do
            for d = 1, hi - lo do
              if free(col + d, gap) then
                moved = col + d
              elseif free(col - d, gap) then
                moved = col - d
              end
              if moved then
                break
              end
            end
            if moved then
              break
            end
          end
          if not moved then
            return nil
          end
          port_in[i][g] = moved
        end
      end
    end
  end

  -- channel rows: horizontal runs in the gap below a layer. Runs of one group share a row,
  -- runs of different groups share one only when they do not overlap.
  local items, chan = {}, {}
  local seq = 0
  local function push_run(gap, run)
    seq = seq + 1
    run.seq = seq
    chan[gap] = chan[gap] or {}
    table.insert(chan[gap], run)
  end
  local long_count = 0
  for ei, e in ipairs(a.edges) do
    local g = group_of(e)
    local la, lb = a.layer[e.from], a.layer[e.to]
    local xu, xv = port_out[e.from][g], port_in[e.to][g]
    local idx = #items + 1
    local it = { e = ei, g = g, la = la, lb = lb, xu = xu, xv = xv, straight = false, lane = nil, k = 0, k1 = 0, k2 = 0 }
    if lb == la + 1 then
      if xu ~= xv then
        push_run(la, { item = idx, g = g, lo = math.min(xu, xv), hi = math.max(xu, xv), field = 0 })
      else
        it.straight = true
      end
    else
      long_count = long_count + 1
      local lane = (long_count - 1) % lanes + 1
      it.lane = lane
      local lane_x = area_w + 1 + 2 * (lane - 1)
      push_run(la, { item = idx, g = g, lo = math.min(xu, lane_x), hi = math.max(xu, lane_x), field = 1 })
      push_run(lb - 1, { item = idx, g = g, lo = math.min(xv, lane_x), hi = math.max(xv, lane_x), field = 2 })
    end
    items[idx] = it
  end
  local rows_in_gap = {}
  for gap, list in pairs(chan) do
    table.sort(list, function(p, q)
      if p.lo ~= q.lo then
        return p.lo < q.lo
      end
      if p.hi ~= q.hi then
        return p.hi < q.hi
      end
      if p.g ~= q.g then
        return p.g < q.g
      end
      return p.seq < q.seq
    end)
    local rows = {}
    for ri, run in ipairs(list) do
      local k = 1
      while rows[k] do
        local clash = false
        for _, o in ipairs(rows[k]) do
          if run.g ~= list[o].g and run.lo <= list[o].hi and list[o].lo <= run.hi then
            clash = true
            break
          end
        end
        if not clash then
          break
        end
        k = k + 1
      end
      rows[k] = rows[k] or {}
      table.insert(rows[k], ri)
      if run.field == 0 then
        items[run.item].k = k
      elseif run.field == 1 then
        items[run.item].k1 = k
      else
        items[run.item].k2 = k
      end
    end
    rows_in_gap[gap] = #rows
  end

  local y_top, y_bot = {}, {}
  local y = 0
  for l = 1, max_layer do
    local h = 0
    for _, i in ipairs(layers[l]) do
      h = math.max(h, boxes[i].h)
    end
    y_top[l] = y
    y_bot[l] = y + h - 1
    y = y_bot[l] + 1
    if l < max_layer then
      y = y + (rows_in_gap[l] or 0) + 1
    end
  end
  local canvas_h = y

  -- the canvas: cells[row + 1][col + 1], rows and columns counted from 0 outside
  local cells, occ = {}, {}
  for r = 1, canvas_h do
    cells[r], occ[r] = {}, {}
    for c = 1, width do
      cells[r][c] = " "
      occ[r][c] = false
    end
  end
  local function put_text(row, col, s)
    for _, ch in ipairs(text.chars(clean(s))) do
      local cw = dw(ch)
      if cw ~= 0 then
        if col + cw > width then
          return
        end
        cells[row + 1][col + 1] = ch
        if cw == 2 then
          cells[row + 1][col + 2] = "" -- the second half of a wide character
        end
        col = col + cw
      end
    end
  end
  for i = 1, n do
    local b, x0, y0 = boxes[i], x[i], y_top[a.layer[i]]
    for row = y0, y0 + b.h - 1 do
      for col = x0, x0 + b.w - 1 do
        occ[row + 1][col + 1] = true
      end
    end
    local bar = string.rep("─", b.w - 2)
    put_text(y0, x0, "┌" .. bar .. "┐")
    for k, l in ipairs(b.lines) do
      put_text(y0 + k, x0, "│ " .. l .. string.rep(" ", math.max(b.inner - dw(l), 0)) .. " │")
    end
    put_text(y0 + b.h - 1, x0, "└" .. bar .. "┘")
  end

  -- lines, as connection bits per cell and per group
  local conn, bad = {}, false
  for r = 1, canvas_h do
    conn[r] = {}
  end
  local function add(row, col, bits, g, now)
    if col < 0 or col >= width or row < 0 or row >= canvas_h then
      bad = true
      return
    end
    local cell = conn[row + 1][col + 1]
    if not cell then
      cell = {}
      conn[row + 1][col + 1] = cell
    end
    local m = cell[g]
    if not m then
      m = { 0, false }
      cell[g] = m
    end
    m[1] = bit.bor(m[1], bits)
    m[2] = m[2] or now
  end
  local function vseg(col, y1, y2, g, now)
    for row = y1, y2 - 1 do
      add(row, col, S, g, now)
      add(row + 1, col, N, g, now)
    end
  end
  local function hseg(row, x1, x2, g, now)
    for col = x1, x2 - 1 do
      add(row, col, E, g, now)
      add(row, col + 1, W, g, now)
    end
  end
  for _, it in ipairs(items) do
    local e = a.edges[it.e]
    local g, xu, xv = it.g, it.xu, it.xv
    local yb = y_top[it.la] + boxes[e.from].h - 1
    local ya = y_top[it.lb] - 1
    local now = is_now(mark(e.from)) or is_now(mark(e.to))
    if it.straight then
      vseg(xu, yb, ya, g, now)
    elseif it.lane then
      local lane_x = area_w + 1 + 2 * (it.lane - 1)
      local yc1 = y_bot[it.la] + it.k1
      local yc2 = y_bot[it.lb - 1] + it.k2
      vseg(xu, yb, yc1, g, now)
      hseg(yc1, xu, lane_x, g, now)
      vseg(lane_x, yc1, yc2, g, now)
      hseg(yc2, xv, lane_x, g, now)
      vseg(xv, yc2, ya, g, now)
    else
      local yc = y_bot[it.la] + it.k
      vseg(xu, yb, yc, g, now)
      hseg(yc, math.min(xu, xv), math.max(xu, xv), g, now)
      vseg(xv, yc, ya, g, now)
    end
  end
  if bad then
    return nil
  end
  local estyle = {} -- estyle[row + 1][col + 1]: nil, "plain" or "now"
  for row = 1, canvas_h do
    estyle[row] = {}
    for _, c1 in ipairs(sorted_keys(conn[row])) do
      if not occ[row][c1] then
        local cell = conn[row][c1]
        local ms = {}
        for _, g in ipairs(sorted_keys(cell)) do
          ms[#ms + 1] = cell[g]
        end
        local glyph, now
        if #ms == 1 then
          glyph, now = glyph_of(ms[1][1]), ms[1][2]
        elseif #ms == 2 and ((ms[1][1] == N + S and ms[2][1] == E + W) or (ms[1][1] == E + W and ms[2][1] == N + S)) then
          -- a crossing: the vertical line goes on, the horizontal one is cut
          glyph = "│"
          now = ms[1][1] == N + S and ms[1][2] or ms[2][2]
        else
          return nil -- lines of two groups touch: there is no honest picture of this plan
        end
        cells[row][c1] = glyph
        estyle[row][c1] = now and "now" or "plain"
      end
    end
  end
  for _, it in ipairs(items) do
    local e = a.edges[it.e]
    cells[y_top[it.la] + boxes[e.from].h - 1 + 1][it.xu + 1] = "┬"
    cells[y_top[it.lb] - 1 + 1][it.xv + 1] = "▼"
  end

  -- the reason beside an arrowhead, when there is room (once for each arrowhead)
  local labeled = {}
  for _, it in ipairs(items) do
    local e = a.edges[it.e]
    local key = e.to .. ":" .. it.xv
    if e.why ~= "" and not labeled[key] then
      local ya = y_top[it.lb] - 1
      local start = it.xv + 2
      local free = 0
      while start + free < width and free < 28 do
        local c = start + free
        if cells[ya + 1][c + 1] ~= " " or conn[ya + 1][c + 1] or occ[ya + 1][c + 1] then
          break
        end
        free = free + 1
      end
      if free >= 8 then
        put_text(ya, start, fit(e.why, free))
        labeled[key] = true
      end
    end
  end

  -- canvas to lines, with the colours
  local map = { lines = {}, spans = {}, row_step = {}, regions = {} }
  for row = 1, canvas_h do
    map.lines[row] = (table.concat(cells[row]):gsub("%s+$", ""))
    map.row_step[row] = false
  end
  for _, ids in ipairs(layers) do
    for _, i in ipairs(ids) do
      local x0, y0 = x[i], y_top[a.layer[i]]
      local kind = kind_of(mark(i))
      for row = y0, y0 + boxes[i].h - 1 do
        if not map.row_step[row + 1] then
          map.row_step[row + 1] = i -- boxes side by side share rows: the leftmost owns them
        end
        map.regions[#map.regions + 1] = { row = row + 1, start = x0, ["end"] = x0 + boxes[i].w, step = i }
        if kind then
          map.spans[#map.spans + 1] = { row = row + 1, start = x0, ["end"] = x0 + boxes[i].w, kind = kind }
        end
      end
    end
  end
  for row = 1, canvas_h do
    local col = 1
    while col <= width do
      local style = (not occ[row][col] and cells[row][col] ~= " ") and estyle[row][col] or nil
      if style then
        local last = col
        while last + 1 <= width and not occ[row][last + 1] and cells[row][last + 1] ~= " " and estyle[row][last + 1] == style do
          last = last + 1
        end
        map.spans[#map.spans + 1] = {
          row = row,
          start = col - 1,
          ["end"] = last,
          kind = style == "now" and "link_now" or "link",
        }
        col = last + 1
      else
        col = col + 1
      end
    end
  end

  -- every reason, below the picture
  local sorted = {}
  for _, e in ipairs(a.edges) do
    if e.why ~= "" then
      sorted[#sorted + 1] = e
    end
  end
  table.sort(sorted, function(p, q)
    if p.to ~= q.to then
      return p.to < q.to
    end
    return p.from < q.from
  end)
  if #sorted > 0 then
    map.lines[#map.lines + 1] = ""
    for _, e in ipairs(sorted) do
      vim.list_extend(map.lines, hang(("%d -> %d  "):format(e.from, e.to), e.why, width))
    end
  end
  for i = #map.row_step + 1, #map.lines do
    map.row_step[i] = false
  end
  for i, line in ipairs(map.lines) do
    map.lines[i] = clean(line)
  end
  if height > 0 and #map.lines > height then
    return nil -- the window cannot show all of it
  end
  return map
end

return M
