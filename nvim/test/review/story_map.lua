-- The story map, ported from src/storymap/: text helpers, layout, tree and graph.
-- The Rust tests are the spec. Steps count from 1 here.
local H = require("helper")
local text = require("revai.story.map.text")
local layout = require("revai.story.map.layout")
local map = require("revai.story.map")
local dw = text.dw

local function step(path, first, last, t)
  return { path = path, first = first, last = last, text = t }
end
local function lk(from, to, why)
  return { from = from, to = to, why = why or "" }
end
local function no_control(s)
  return s:find("%c") == nil
end

-- ---- text
H.check("text.clean: control characters become spaces", text.clean("a\tb\27c\nd") == "a b c d")
H.check("text.fit: cut on the right", text.fit("hello world", 8) == "hello..." and text.fit("hi", 8) == "hi" and text.fit("hello", 2) == ".." and text.fit("長長長長", 7) == "長長...")
H.check("text.fit_left: cut on the left", text.fit_left("src/storymap/mod.rs", 10) == ".../mod.rs" and text.fit_left("a.rs", 10) == "a.rs")
H.check("text.wrap: words, long words, empty", H.same(text.wrap("one two three", 7), { "one two", "three" }) and H.same(text.wrap("abcdefghij", 4), { "abcd", "efgh", "ij" }) and H.same(text.wrap("", 5), { "" }))
local wide = text.wrap("長長長長長", 4)
local wide_ok = true
for _, l in ipairs(wide) do
  wide_ok = wide_ok and dw(l) <= 4
end
H.check("text.wrap: wide characters stay inside the width", wide_ok, wide)
H.check("text.hang: the first line has the lead, the others are indented", H.same(text.hang("↳ ", "one two three", 9), { "↳ one two", "  three" }), text.hang("↳ ", "one two three", 9))

-- ---- file names are wrapped at the slashes, never cut
local pieces = text.wrap_path("src/storymap/graph.rs", 12)
H.check("wrap_path: breaks after a slash, keeps every character", H.same(pieces, { "src/", "storymap/", "graph.rs" }) and table.concat(pieces) == "src/storymap/graph.rs", pieces)
H.check("wrap_path: a short path stays one piece", H.same(text.wrap_path("a.rs", 20), { "a.rs" }))
local long_piece = text.wrap_path("averyveryverylongfilenamewithoutslashes.lua", 10)
local long_ok = table.concat(long_piece) == "averyveryverylongfilenamewithoutslashes.lua"
for _, p in ipairs(long_piece) do
  long_ok = long_ok and dw(p) <= 10
end
H.check("wrap_path: a name with no slash is split by width, nothing is lost", long_ok, long_piece)
local wide_path = "src/長い/ディレクトリ/とても長い名前のファイル.rs"
local wide_pieces = text.wrap_path(wide_path, 9)
local wide_path_ok = table.concat(wide_pieces) == wide_path
for _, p in ipairs(wide_pieces) do
  wide_path_ok = wide_path_ok and dw(p) <= 9
end
H.check("wrap_path: wide characters, nothing is lost", wide_path_ok, wide_pieces)

-- ---- layout
local a = layout.analyze(3, { lk(1, 2, "a"), lk(2, 3, "b") })
H.check("layout: chain layers, roots, parents", H.same(a.layer, { 1, 2, 3 }) and H.same(a.roots, { 1 }) and a.parent[2] == 1 and a.parent[3] == 2, a)
a = layout.analyze(3, { lk(1, 2), lk(1, 3) })
H.check("layout: fan out", H.same(a.children[1], { 2, 3 }) and a.layer[2] == 2 and a.layer[3] == 2)
a = layout.analyze(3, { lk(2, 3, "from one"), lk(1, 3, "from zero") })
H.check("layout: two parents, the lowest step is the parent", a.parent[3] == 1 and #a.extra[3] == 1 and a.edges[a.extra[3][1]].from == 2 and a.layer[3] == 2 and H.same(a.roots, { 1, 2 }))
a = layout.analyze(3, { lk(1, 2), lk(2, 3), lk(1, 3) })
H.check("layout: a long link makes a deeper layer", H.same(a.layer, { 1, 2, 3 }))
a = layout.analyze(3, { lk(3, 1, "back"), lk(1, 2, "a"), lk(2, 3, "b") })
local pairs_ = {}
for _, e in ipairs(a.edges) do
  pairs_[#pairs_ + 1] = e.from .. ">" .. e.to
end
H.check("layout: a cycle is broken in step order", H.same(pairs_, { "1>2", "2>3" }) and H.same(a.roots, { 1 }), pairs_)
a = layout.analyze(2, { lk(1, 1, "self"), lk(1, 6, "far"), lk(1, 2, "a"), lk(1, 2, "b"), lk(1, 2, "") })
H.check("layout: self, missing and repeated links", #a.edges == 1 and a.edges[1].why == "a; b", a.edges)
a = layout.analyze(3, {})
H.check("layout: no links are all roots", H.same(a.roots, { 1, 2, 3 }) and H.same(a.layer, { 1, 1, 1 }) and #a.edges == 0)

-- ---- tree
local function three()
  return { step("src/a.rs", 3, 9, "adds x"), step("src/b.rs", 1, 1, "uses x"), step("README.md", 1, 2, "docs") },
    { lk(1, 2, "b calls a"), lk(2, 3, "docs describe b") }
end
local s3, k3 = three()
local t = map.tree(s3, k3, { "done", "now", "later" }, 60)
local expect = {
  "✓ 1  src/a.rs",
  "│    lines 3 to 9",
  "│    adds x",
  "└─ ▶ 2  src/b.rs",
  "   │    ↳ b calls a",
  "   │    line 1",
  "   │    uses x",
  "   └─ ○ 3  README.md",
  "           ↳ docs describe b",
  "           lines 1 to 2",
  "           docs",
}
H.check("tree: a chain draws branches and reasons", H.same(t.lines, expect), t.lines)

local fan = map.tree({ step("a", 1, 1, "one"), step("b", 1, 1, "two"), step("c", 1, 1, "three") }, { lk(1, 3, "x"), lk(2, 3, "y") }, { "later", "later", "later" }, 50)
local fan_text = table.concat(fan.lines, "\n")
H.check("tree: fan in, extra parents are listed", (fan_text:find("├─ ○ 3", 1, true) or fan_text:find("└─ ○ 3", 1, true)) and fan_text:find("↳ x", 1, true) and fan_text:find("↳ also from 2: y", 1, true) and fan_text:find("○ 2", 1, true), fan_text)

local s_wide, k_wide = three()
s_wide[1].path = "src/長い/ディレクトリ/とても長い名前のファイル.rs"
s_wide[2].text = "a long sentence that has to wrap several times inside a narrow window"
local fits = true
for _, w in ipairs({ 12, 20, 33, 60, 120 }) do
  local m = map.tree(s_wide, k_wide, { "later", "later", "later" }, w)
  for _, line in ipairs(m.lines) do
    fits = fits and dw(line) <= w and no_control(line)
  end
  fits = fits and #m.row_step == #m.lines
  for _, sp in ipairs(m.spans) do
    fits = fits and sp.start <= sp["end"] and sp["end"] <= dw(m.lines[sp.row])
  end
end
H.check("tree: lines fit the width, with wide characters, and spans stay inside", fits)

local s_wrap, k_wrap = three()
s_wrap[2].text = "one two three four five six seven eight nine ten"
local wrapped = table.concat(map.tree(s_wrap, k_wrap, { "later", "later", "later" }, 30).lines, " ")
local all_words = true
for _, w in ipairs({ "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten" }) do
  all_words = all_words and wrapped:find(w, 1, true) ~= nil
end
H.check("tree: text is wrapped, not cut", all_words and not wrapped:find("...", 1, true), wrapped)

local function rows_of(m, kind)
  local rows, last = {}, nil
  for _, sp in ipairs(m.spans) do
    if sp.kind == kind and sp.row ~= last then
      rows[#rows + 1] = sp.row
      last = sp.row
    end
  end
  return rows
end
local function has(list, v)
  return vim.tbl_contains(list, v)
end
H.check("tree: marks follow the play state", H.same(rows_of(t, "done"), { 1, 2, 3 }) and rows_of(t, "now")[1] == 4 and has(rows_of(t, "link_now"), 5) and has(rows_of(t, "link"), 2) and t.lines[8]:find("○", 1, true) ~= nil, { rows_of(t, "done"), rows_of(t, "now"), rows_of(t, "link_now"), rows_of(t, "link") })
H.check("tree: row_step covers every line", #t.row_step == #t.lines and t.row_step[1] == 1 and t.row_step[4] == 2 and t.row_step[11] == 3)

local one = map.tree({ step("a.rs", 1, 1, "only") }, {}, { "later" }, 40)
H.check("tree: one step, no steps, no links", one.lines[1] == "○ 1  a.rs" and #map.tree({}, {}, {}, 40).lines == 0 and #map.tree(s3, {}, { "later", "later", "later" }, 40).lines >= 9)

local steps30, links30 = {}, {}
for i = 1, 30 do
  steps30[i] = step("src/f" .. i .. ".rs", 1, 2, "x")
  if i > 1 then
    links30[#links30 + 1] = lk(i - 1, i, "next")
  end
end
local later30 = {}
for i = 1, 30 do
  later30[i] = "later"
end
local ok30 = true
for _, w in ipairs({ 40, 60, 80, 90 }) do
  local m = map.tree(steps30, links30, later30, w)
  ok30 = ok30 and #m.lines >= 30
  for _, line in ipairs(m.lines) do
    ok30 = ok30 and dw(line) <= w and not line:match("%.%.%.$")
  end
  for i = 1, 30 do
    local found = false
    for _, line in ipairs(m.lines) do
      if line:find(("○ %d  "):format(i), 1, true) and vim.endswith(line, "f" .. i .. ".rs") then
        found = true
      end
    end
    ok30 = ok30 and found
  end
end
H.check("tree: thirty steps in a chain stay readable at every width", ok30)

local regions_ok = true
for row, line in ipairs(t.lines) do
  local r = vim.tbl_filter(function(x)
    return x.row == row
  end, t.regions)
  regions_ok = regions_ok and #r == 1 and r[1].start == 0 and r[1]["end"] == dw(line) and r[1].step == t.row_step[row]
end
H.check("tree: regions cover every line across its width", regions_ok)

local cyc = map.tree(s3, { lk(1, 2, "a"), lk(2, 1, "back"), lk(3, 3, "self"), lk(1, 10, "far"), lk(2, 3, "b"), lk(3, 1, "loop") }, { "later", "later", "later" }, 50)
H.check("tree: cycles, self links and missing links do not break it", table.concat(cyc.lines, "\n"):find("○ 3", 1, true) ~= nil)

-- ---- graph
local function steps_n(n)
  local out = {}
  for i = 1, n do
    out[i] = step("f" .. i .. ".rs", 1, 1, "what " .. i)
  end
  return out
end
local function links_of(pairs_list)
  local out = {}
  for _, p in ipairs(pairs_list) do
    out[#out + 1] = lk(p[1], p[2], ("why %d%d"):format(p[1], p[2]))
  end
  return out
end
local function laters(n)
  local out = {}
  for i = 1, n do
    out[i] = "later"
  end
  return out
end
local function draw(n, pairs_list, width)
  return map.graph(steps_n(n), links_of(pairs_list), laters(n), width, 400)
end
local function count(m, glyph)
  local n = 0
  for _, l in ipairs(m.lines) do
    n = n + select(2, l:gsub(glyph, ""))
  end
  return n
end

-- reading the picture back, the way a person does
local ARMS = { ["│"] = "ns", ["─"] = "ew", ["┌"] = "se", ["┐"] = "sw", ["└"] = "ne", ["┘"] = "nw", ["├"] = "nse", ["┤"] = "nsw", ["┬"] = "esw", ["┴"] = "enw", ["┼"] = "nesw", ["▼"] = "n" }
local function grid(m)
  local g = {}
  for i, l in ipairs(m.lines) do
    g[i] = text.chars(l)
  end
  return g
end
local function boxes_of(g)
  local out = {}
  for r, row in ipairs(g) do
    for c, ch in ipairs(row) do
      if ch == "┌" then
        local right
        for x = c + 1, #row do
          if row[x] == "┐" then
            right = x
            break
          end
        end
        local closed = right ~= nil
        for x = c + 1, (right or 0) - 1 do
          closed = closed and row[x] == "─"
        end
        local bottom
        if closed then
          for y = r + 1, #g do
            if g[y][c] == "└" then
              bottom = y
              break
            end
          end
        end
        if bottom then
          local head = table.concat(g[r + 1], "", c + 2, right - 1)
          out[#out + 1] = { step = tonumber(head:match("%d+")), top = r, bottom = bottom, left = c, right = right }
        end
      end
    end
  end
  return out
end
local function arrows(m)
  local g = grid(m)
  local bs = boxes_of(g)
  local function in_box(r, c)
    for _, b in ipairs(bs) do
      if r >= b.top and r <= b.bottom and c >= b.left and c <= b.right then
        return b
      end
    end
  end
  local function at(r, c)
    return g[r] and g[r][c]
  end
  local out = {}
  for r, row in ipairs(g) do
    for c, ch in ipairs(row) do
      if ch == "▼" and not in_box(r, c) then
        local target
        for _, b in ipairs(bs) do
          if b.top == r + 1 and c > b.left and c < b.right then
            target = b.step
          end
        end
        assert(target, "an arrowhead above a box")
        local seen, queue, sources = { [r .. ":" .. c] = true }, { { r, c } }, {}
        while #queue > 0 do
          local cur = table.remove(queue)
          local cr, cc = cur[1], cur[2]
          for d in (ARMS[at(cr, cc)] or ""):gmatch(".") do
            local dr, dc, need
            if d == "n" then
              dr, dc, need = -1, 0, "s"
            elseif d == "s" then
              dr, dc, need = 1, 0, "n"
            elseif d == "e" then
              dr, dc, need = 0, 1, "w"
            else
              dr, dc, need = 0, -1, "e"
            end
            local nr, nc = cr + dr, cc + dc
            if nr >= 1 and nc >= 1 then
              if (d == "e" or d == "w") and at(nr, nc) == "│" and not in_box(nr, nc) then
                nc = nc + dc -- a vertical line over this one: it goes on beyond the crossing
              end
              local nch = nc >= 1 and at(nr, nc) or nil
              if nch then
                local b = in_box(nr, nc)
                if b then
                  if nch == "┬" and nr == b.bottom and d == "n" then
                    sources[b.step] = true
                  end
                elseif (ARMS[nch] or ""):find(need, 1, true) and not seen[nr .. ":" .. nc] then
                  seen[nr .. ":" .. nc] = true
                  queue[#queue + 1] = { nr, nc }
                end
              end
            end
          end
        end
        out[#out + 1] = { target = target, sources = vim.tbl_keys(sources) }
      end
    end
  end
  return out
end
--- Every arrowhead reaches only real sources of its box, and every link is reached.
local function links_ok(m, pairs_list, label)
  local want, got = {}, {}
  for _, p in ipairs(pairs_list) do
    want[p[1] .. ">" .. p[2]] = true
  end
  for _, ar in ipairs(arrows(m)) do
    for _, s in ipairs(ar.sources) do
      if not want[s .. ">" .. ar.target] then
        return false, ("%s: the picture links %d -> %d but the plan does not\n%s"):format(label, s, ar.target, table.concat(m.lines, "\n"))
      end
      got[s .. ">" .. ar.target] = true
    end
  end
  for _, p in ipairs(pairs_list) do
    if not got[p[1] .. ">" .. p[2]] then
      return false, ("%s: the link %d -> %d is not drawn\n%s"):format(label, p[1], p[2], table.concat(m.lines, "\n"))
    end
  end
  return true
end
local function box(bs, s)
  for _, b in ipairs(bs) do
    if b.step == s then
      return b
    end
  end
end

local m = draw(3, { { 1, 2 }, { 2, 3 } }, 80)
local bs = m and boxes_of(grid(m))
H.check("graph: a chain has an arrow into each box, going down", m ~= nil and count(m, "▼") == 2 and #bs == 3 and box(bs, 1).top < box(bs, 2).top and box(bs, 2).top < box(bs, 3).top and links_ok(m, { { 1, 2 }, { 2, 3 } }, "chain"))

m = draw(3, { { 1, 2 }, { 1, 3 } }, 80)
bs = m and boxes_of(grid(m))
H.check("graph: a fan out has one trunk, and the children sit side by side", m ~= nil and count(m, "▼") == 2 and count(m, "┬") == 1 and links_ok(m, { { 1, 2 }, { 1, 3 } }, "fan out") and box(bs, 2).top == box(bs, 3).top)

m = draw(3, { { 1, 3 }, { 2, 3 } }, 80)
H.check("graph: two parents have one arrowhead", m ~= nil and count(m, "▼") == 1 and links_ok(m, { { 1, 3 }, { 2, 3 } }, "merge"))

local lane_pairs = { { 1, 2 }, { 2, 3 }, { 1, 3 } }
m = draw(3, lane_pairs, 80)
local lane_ok = m ~= nil
if m then
  local g = grid(m)
  local mid = box(boxes_of(g), 2)
  for r = mid.top, mid.bottom do
    local last = 0
    for c, ch in ipairs(g[r]) do
      if ch == "│" then
        last = c
      end
    end
    lane_ok = lane_ok and last > mid.right
  end
  lane_ok = lane_ok and count(m, "▼") == 3 and links_ok(m, lane_pairs, "lane")
end
H.check("graph: a long link uses a lane, and no box is crossed", lane_ok)

m = draw(4, { { 1, 2 }, { 1, 3 }, { 2, 4 }, { 3, 4 } }, 100)
local closed = m ~= nil
if m then
  local g = grid(m)
  local b4 = boxes_of(g)
  closed = closed and #b4 == 4
  for _, b in ipairs(b4) do
    closed = closed and b.bottom - b.top >= 3
    for r = b.top + 1, b.bottom - 1 do
      closed = closed and g[r][b.left] == "│" and g[r][b.right] == "│"
    end
    closed = closed and table.concat(m.lines, "\n"):find("what " .. b.step, 1, true) ~= nil
  end
end
H.check("graph: boxes stay closed and keep their text", closed)

local lr = links_of({ { 1, 2 } })
lr[1].why = "main calls it"
m = map.graph(steps_n(2), lr, laters(2), 80, 100)
local beside, listed = false, false
for _, l in ipairs(m and m.lines or {}) do
  beside = beside or l:find("▼ main calls it", 1, true) ~= nil
  listed = listed or vim.startswith(l, "1 -> 2  main calls it")
end
H.check("graph: the reason sits beside the arrow and is listed below", beside and listed, m and m.lines)

H.check("graph: nil when the boxes do not fit", draw(4, {}, 60) == nil and draw(2, { { 1, 2 } }, 19) == nil and draw(2, { { 1, 2 } }, 20) ~= nil and draw(0, {}, 80) == nil)

local chain12 = {}
for i = 1, 11 do
  chain12[#chain12 + 1] = { i, i + 1 }
end
local full = map.graph(steps_n(12), links_of(chain12), laters(12), 100, 1000)
H.check("graph: nil when taller than the window", full ~= nil and map.graph(steps_n(12), links_of(chain12), laters(12), 100, #full.lines - 1) == nil and map.graph(steps_n(12), links_of(chain12), laters(12), 100, #full.lines) ~= nil)

local sw = steps_n(3)
sw[1].path = "src/長い/ディレクトリ/とても長い名前のファイル.rs"
sw[2].text = "長い説明長い説明長い説明長い説明長い説明長い説明"
local wide_graph_ok = true
for _, w in ipairs({ 70, 90, 130 }) do
  local mw = map.graph(sw, links_of({ { 1, 2 }, { 1, 3 } }), laters(3), w, 300)
  for _, line in ipairs(mw and mw.lines or {}) do
    wide_graph_ok = wide_graph_ok and dw(line) <= w and no_control(line)
  end
  for _, sp in ipairs(mw and mw.spans or {}) do
    wide_graph_ok = wide_graph_ok and sp["end"] <= w and sp.start < sp["end"]
  end
end
H.check("graph: lines fit the width with wide characters", wide_graph_ok)

m = map.graph(steps_n(3), links_of({ { 1, 2 }, { 2, 1 }, { 3, 3 }, { 1, 10 }, { 2, 3 }, { 3, 1 } }), laters(3), 100, 300)
H.check("graph: cycles, self links and missing links are left out", m ~= nil and links_ok(m, { { 1, 2 }, { 2, 3 } }, "cycle"))

m = map.graph(steps_n(3), links_of({ { 1, 2 }, { 2, 3 } }), { "done", "now", "later" }, 80, 300)
local kinds = {}
for _, sp in ipairs(m and m.spans or {}) do
  kinds[sp.kind] = true
end
local now_box = m and box(boxes_of(grid(m)), 2)
H.check("graph: marks colour the boxes and the links of the current step", m ~= nil and kinds.done and kinds.now and kinds.link_now and m.row_step[now_box.top] == 2, kinds)

m = draw(3, { { 1, 2 }, { 1, 3 } }, 100)
local regions_graph_ok = m ~= nil
if m then
  bs = boxes_of(grid(m))
  for _, b in ipairs(bs) do
    for row = b.top, b.bottom do
      local r = vim.tbl_filter(function(x)
        return x.row == row and x.step == b.step
      end, m.regions)
      regions_graph_ok = regions_graph_ok and #r == 1 and r[1].start == b.left - 1 and r[1]["end"] == b.right
    end
  end
  regions_graph_ok = regions_graph_ok and box(bs, 2).top == box(bs, 3).top and box(bs, 2).right < box(bs, 3).left
end
H.check("graph: regions are the rectangles of the boxes", regions_graph_ok)

local cross = { { 1, 4 }, { 2, 3 } }
m = draw(4, cross, 100)
H.check("graph: a crossing keeps the vertical line whole, with no junction", m ~= nil and links_ok(m, cross, "crossing") and count(m, "┼") == 0)

local shapes = {
  { 4, { { 1, 3 }, { 1, 4 }, { 2, 4 } }, 80 },
  { 5, { { 1, 4 }, { 3, 4 }, { 2, 5 } }, 100 },
  { 5, { { 1, 4 }, { 2, 3 }, { 2, 4 }, { 3, 5 }, { 4, 5 } }, 120 },
}
local shapes_ok, shapes_msg = true, nil
for _, sh in ipairs(shapes) do
  local ms = draw(sh[1], sh[2], sh[3])
  local ok, why = ms ~= nil, nil
  if ms then
    ok, why = links_ok(ms, sh[2], vim.inspect(sh[2]))
  else
    why = "not drawn: " .. vim.inspect(sh[2])
  end
  if not ok then
    shapes_ok, shapes_msg = false, why
  end
end
H.check("graph: named shapes show no false link", shapes_ok, shapes_msg)

math.randomseed(20261217)
local total, drawn, bad_round = 0, 0, nil
for round = 1, 150 do
  local n = 3 + math.random(0, 4)
  local plist = {}
  for f = 1, n - 1 do
    for to = f + 1, n do
      if math.random(0, 99) < 30 then
        plist[#plist + 1] = { f, to }
      end
    end
  end
  if #plist > 0 then
    total = total + 1
    local width = 70 + math.random(0, 60)
    local mr = draw(n, plist, width)
    if mr then
      drawn = drawn + 1
      local ok, why = links_ok(mr, plist, ("round %d width %d links %s"):format(round, width, vim.inspect(plist)))
      if not ok then
        bad_round = bad_round or why
      end
    end
  end
end
H.check("graph: no arrowhead leads to a step that does not affect it (150 random plans)", bad_round == nil, bad_round)
H.check("graph: most random plans can be drawn", drawn * 10 >= total * 7, { drawn, total })

-- ---- full file names in the tree and in the graph
local LONG = "lua/revai/story/very/deep/folder/panel_with_a_long_name.lua"
local function long_steps()
  return { step(LONG, 3, 9, "adds x"), step("src/b.rs", 1, 1, "uses x") }
end
local function squash(m)
  -- all the text of the map without borders and spaces, to look for a whole name
  return (table.concat(m.lines, ""):gsub("[│┌┐└┘├┤┬┴┼─▼ /]", ""))
end
for _, w in ipairs({ 30, 38, 60 }) do
  local mt = map.tree(long_steps(), { lk(1, 2, "calls it") }, { "now", "later" }, w)
  local joined = {}
  for _, l in ipairs(mt.lines) do
    joined[#joined + 1] = l
  end
  H.check(("tree at width %d: the whole file name is there, no dots"):format(w), squash(mt):find((LONG:gsub("/", "")), 1, true) ~= nil and not table.concat(mt.lines, "\n"):find("...", 1, true), mt.lines)
  local fits_w = true
  for _, l in ipairs(mt.lines) do
    fits_w = fits_w and dw(l) <= w
  end
  H.check(("tree at width %d: every line fits"):format(w), fits_w)
end
local mg = map.graph(long_steps(), { lk(1, 2, "calls it") }, { "now", "later" }, 100, 0)
H.check("graph: the whole file name is there, split over lines, no dots", mg ~= nil and squash(mg):find((LONG:gsub("/", "")), 1, true) ~= nil and not table.concat(mg.lines, "\n"):find("...", 1, true), mg and mg.lines)
H.check("graph: the boxes stay closed with a long name", mg ~= nil and #boxes_of(grid(mg)) == 2)
local mg_text = map.graph({ step(LONG, 1, 1, "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen"), step("b.rs", 1, 1, "x") }, { lk(1, 2, "") }, { "later", "later" }, 100, 0)
H.check("graph: a long text is cut, but the file name never is", mg_text ~= nil and squash(mg_text):find((LONG:gsub("/", "")), 1, true) ~= nil, mg_text and mg_text.lines)

-- ---- a step that is the current one and also reviewed
local nd_steps = { step("a.rs", 1, 1, "x"), step("b.rs", 1, 1, "y") }
local nd_links = { lk(1, 2, "calls") }
local nd = map.tree(nd_steps, nd_links, { "now_done", "later" }, 40)
H.check("tree: a current reviewed step shows the arrow and the check", nd.lines[1] == "▶✓ 1  a.rs", nd.lines[1])
local nd_kinds = {}
for _, sp in ipairs(nd.spans) do
  nd_kinds[sp.kind] = true
end
H.check("tree: it is lit as the current step, and the link under it is lit", nd_kinds.now and not nd_kinds.done and nd_kinds.link_now, nd_kinds)
local ndg = map.graph(nd_steps, nd_links, { "now_done", "later" }, 80, 0)
local ndg_kinds = {}
for _, sp in ipairs(ndg and ndg.spans or {}) do
  ndg_kinds[sp.kind] = true
end
H.check("graph: the box shows the arrow and the check, lit as current, with a lit link", ndg ~= nil and table.concat(ndg.lines, "\n"):find("▶✓ 1  a.rs", 1, true) ~= nil and ndg_kinds.now and ndg_kinds.link_now and not ndg_kinds.done, ndg and ndg.lines)

-- ---- render and links
local r_small = map.render(s3, k3, { "later", "later", "later" }, 19, 100)
H.check("render: the tree when the graph does not fit", r_small.lines[1] == "○ 1  src/a.rs", r_small.lines[1])
local r_big = map.render(s3, k3, { "later", "later", "later" }, 100, 100)
H.check("render: the graph when it fits", r_big.lines[1]:find("┌", 1, true) ~= nil, r_big.lines[1])

local chain, given = map.resolve_links(3, nil, { "w1", "w2", "w3" })
H.check("resolve_links: no list gives a chain with the reasons of the steps", not given and H.same(chain, { lk(1, 2, "w2"), lk(2, 3, "w3") }), chain)
local agent, from_agent = map.resolve_links(3, { lk(1, 3, "x") }, { "w1", "w2", "w3" })
H.check("resolve_links: the agent's list is used as it is, even an empty one", from_agent and #agent == 1 and select(2, map.resolve_links(3, {}, {})) == true)
