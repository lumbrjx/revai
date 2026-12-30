-- The story map in Neovim.
--   The side panel: the tree, under the file browser (or a narrow split on the left), live with the walk.
--   The float: the graph (boxes joined by lines) when it fits, else the tree.
-- Both: j and k move between steps, Enter goes to that step's code, q closes.
local map = require("revai.story.map")
local text = require("revai.story.map.text")

local M = {}

local ns = vim.api.nvim_create_namespace("revai_story_map")
local HL = { now = "RevaiMapNow", done = "RevaiMapDone", link = "RevaiMapLink", link_now = "RevaiMapLinkNow" }

local panel -- { buf, win, map } of the side panel
local float -- { buf, win, map } of the graph float

local function story()
  return require("revai.story")
end

local function valid(w)
  return w ~= nil and w.win ~= nil and vim.api.nvim_win_is_valid(w.win)
end

--- The byte index where display column `col` starts in `line`.
local function byte_of(line, col)
  local used, bytes = 0, 0
  for _, ch in ipairs(text.chars(line)) do
    if used >= col then
      break
    end
    used = used + text.dw(ch)
    bytes = bytes + #ch
  end
  return bytes
end

local function draw(buf, m)
  vim.bo[buf].modifiable = true
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, m.lines)
  vim.bo[buf].modifiable = false
  vim.api.nvim_buf_clear_namespace(buf, ns, 0, -1)
  for _, sp in ipairs(m.spans) do
    local line = m.lines[sp.row]
    local b1, b2 = byte_of(line, sp.start), byte_of(line, sp["end"])
    if line and b2 > b1 then
      vim.api.nvim_buf_set_extmark(buf, ns, sp.row - 1, b1, {
        end_col = b2,
        hl_group = HL[sp.kind],
        priority = (sp.kind == "link" or sp.kind == "link_now") and 200 or 100,
      })
    end
  end
end

--- The step under a position of the map: its box or its lines.
local function step_at(m, row, col)
  for _, r in ipairs(m.regions) do
    if r.row == row and col >= r.start and col < r["end"] then
      return r.step
    end
  end
  return m.row_step[row] or nil
end

--- Put the cursor on the first cell of a step, and show its rows.
local function focus(w, step)
  local m = w.map
  for _, r in ipairs(m.regions) do
    if r.step == step then
      local line = m.lines[r.row] or ""
      pcall(vim.api.nvim_win_set_cursor, w.win, { r.row, byte_of(line, r.start + 2) })
      vim.api.nvim_win_call(w.win, function()
        local top = vim.fn.line("w0")
        local bottom = vim.fn.line("w$")
        if r.row < top + 1 or r.row > bottom - 3 then
          vim.fn.winrestview({ topline = math.max(1, r.row - 2) })
        end
      end)
      return
    end
  end
end

local function cursor_step(w)
  local pos = vim.api.nvim_win_get_cursor(w.win)
  local line = w.map.lines[pos[1]] or ""
  return step_at(w.map, pos[1], vim.fn.strdisplaywidth(line:sub(1, pos[2])))
end

--- A window of the code: a normal window that is not the panel, the browser or a float.
local function code_window()
  local prev = vim.fn.win_getid(vim.fn.winnr("#"))
  local function ok(w)
    return vim.api.nvim_win_is_valid(w)
      and vim.api.nvim_win_get_config(w).relative == ""
      and vim.bo[vim.api.nvim_win_get_buf(w)].buftype == ""
  end
  if prev ~= 0 and ok(prev) then
    return prev
  end
  for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    if ok(w) then
      return w
    end
  end
end

M.code_window = code_window

--- Go to the code of a step, in a code window.
local function jump(step)
  local w = code_window()
  if not w then
    vim.notify("revai story: no window for the code", vim.log.levels.WARN)
    return
  end
  vim.api.nvim_set_current_win(w)
  story().goto_step(step)
end

--- `close` closes the window (q, Esc). With `close_on_enter` Enter closes it too, before going to the code.
local function attach_keys(buf, get, close, close_on_enter)
  local function move(delta)
    local w = get()
    if not w then
      return
    end
    local cur = cursor_step(w) or 0
    local target = math.min(math.max(cur + delta, 1), #w.data.steps)
    focus(w, target)
  end
  local function enter()
    local w = get()
    local step = w and cursor_step(w)
    if step then
      if close_on_enter then
        close()
      end
      jump(step)
    end
  end
  local function map_key(lhs, fn)
    vim.keymap.set("n", lhs, fn, { buffer = buf, nowait = true })
  end
  map_key("j", function()
    move(1)
  end)
  map_key("<Down>", function()
    move(1)
  end)
  map_key("k", function()
    move(-1)
  end)
  map_key("<Up>", function()
    move(-1)
  end)
  map_key("<CR>", enter)
  if close then
    map_key("q", close)
    map_key("<Esc>", close)
  end
end

local function window_options(win)
  local wo = vim.wo[win]
  wo.number, wo.relativenumber, wo.signcolumn, wo.foldcolumn = false, false, "no", "0"
  wo.wrap, wo.cursorline, wo.list, wo.spell, wo.colorcolumn = false, true, false, false, ""
  wo.statuscolumn, wo.conceallevel = "", 0
end

--- The data of the map for the current walk, or nil when no walk is on.
local function data_of()
  return story().map_data()
end

--- Draw the side panel again (the walk moved, or the window was resized).
function M.refresh()
  if not valid(panel) then
    panel = nil
    return
  end
  local data = data_of()
  if not data then
    return
  end
  panel.data = data
  panel.map = map.tree(data.steps, data.links, data.marks, vim.api.nvim_win_get_width(panel.win))
  draw(panel.buf, panel.map)
  focus(panel, data.index)
end

function M.is_open()
  return valid(panel)
end

function M.close()
  if valid(panel) then
    pcall(vim.api.nvim_win_close, panel.win, true)
  end
  panel = nil
  M.close_graph()
end

--- Open the side panel: under the file browser, else a narrow split on the left. The cursor stays in the code.
function M.open()
  if valid(panel) then
    return
  end
  if not data_of() then
    return
  end
  local anchor
  for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    if vim.bo[vim.api.nvim_win_get_buf(w)].filetype == "neo-tree" then
      anchor = w
      break
    end
  end
  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].bufhidden = "wipe"
  vim.bo[buf].filetype = "revai-map"
  pcall(vim.api.nvim_buf_set_name, buf, "revai story map")
  local conf = anchor and { split = "below", win = anchor, height = math.max(8, math.floor(vim.api.nvim_win_get_height(anchor) * 0.45)) }
    or { split = "left", win = -1, width = 38 }
  local win = vim.api.nvim_open_win(buf, false, conf)
  window_options(win)
  panel = { buf = buf, win = win, map = { lines = {}, spans = {}, row_step = {}, regions = {} }, data = data_of() }
  attach_keys(buf, function()
    return valid(panel) and panel or nil
  end, M.close, false)
  local group = vim.api.nvim_create_augroup("RevaiStoryPanel", { clear = true })
  vim.api.nvim_create_autocmd("WinClosed", {
    group = group,
    pattern = tostring(win),
    once = true,
    callback = function()
      panel = nil
    end,
  })
  vim.api.nvim_create_autocmd("WinResized", {
    group = group,
    callback = function()
      M.refresh()
    end,
  })
  M.refresh()
end

function M.toggle()
  if valid(panel) then
    M.close()
  else
    if not data_of() then
      vim.notify("revai story: not started", vim.log.levels.WARN)
      return
    end
    M.open()
  end
end

function M.close_graph()
  if valid(float) then
    pcall(vim.api.nvim_win_close, float.win, true)
  end
  float = nil
end

--- The whole story in a float. `kind` is "graph" (the default: boxes and lines when they fit, else
--- the tree) or "tree". The key `t` in the float switches between the two.
---@param kind? "graph" | "tree"
function M.graph(kind)
  if valid(float) then
    M.close_graph()
    return
  end
  local data = data_of()
  if not data then
    vim.notify("revai story: not started", vim.log.levels.WARN)
    return
  end
  local width = math.max(20, math.floor(vim.o.columns * 0.9) - 2)
  local height = math.max(6, math.floor((vim.o.lines - vim.o.cmdheight) * 0.85) - 2)
  --- The map of one kind, and the kind it really is (a graph that does not fit is a tree).
  local function build(k)
    if k == "graph" then
      local g = map.graph(data.steps, data.links, data.marks, width, height)
      if g then
        return g, "graph"
      end
    end
    return map.tree(data.steps, data.links, data.marks, width), "tree"
  end
  local m, shown = build(kind or "graph")
  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].bufhidden = "wipe"
  vim.bo[buf].filetype = "revai-map"
  pcall(vim.api.nvim_buf_set_name, buf, "revai story graph")
  draw(buf, m)
  local function footer(k)
    return (" j k: step   Enter: go there   t: %s   q: close   (%s) "):format(k == "graph" and "tree" or "graph", k)
  end
  local row = math.max(math.floor((vim.o.lines - height) / 2) - 1, 0)
  local col = math.max(math.floor((vim.o.columns - width) / 2) - 1, 0)
  local win = vim.api.nvim_open_win(buf, true, {
    relative = "editor",
    width = width,
    height = math.min(height, math.max(#m.lines, 3)),
    row = row,
    col = col,
    style = "minimal",
    border = "rounded",
    title = (" Story map%s "):format(data.from_agent and "" or " (story order)"),
    footer = footer(shown),
    footer_pos = "center",
  })
  window_options(win)
  float = { buf = buf, win = win, map = m, data = data, shown = shown }
  attach_keys(buf, function()
    return valid(float) and float or nil
  end, M.close_graph, true)
  vim.keymap.set("n", "t", function()
    if not valid(float) then
      return
    end
    local want = float.shown == "graph" and "tree" or "graph"
    local nm, got = build(want)
    if got ~= want then
      vim.notify("revai story: the graph does not fit this window", vim.log.levels.INFO)
      return
    end
    local step = cursor_step(float) or data.index
    float.map, float.shown = nm, got
    draw(float.buf, nm)
    vim.api.nvim_win_set_config(float.win, {
      relative = "editor",
      width = width,
      height = math.min(height, math.max(#nm.lines, 3)),
      row = row,
      col = col,
      footer = footer(got),
      footer_pos = "center",
    })
    focus(float, step)
  end, { buffer = buf, nowait = true })
  focus(float, data.index)
end

return M
