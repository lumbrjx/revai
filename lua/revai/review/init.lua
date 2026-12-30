-- Review mode: the changes of a file, inline, against `HEAD` or another base (see base.lua).
local base = require("revai.review.base")
local blocks = require("revai.review.blocks")
local colors = require("revai.review.colors")
local gutter = require("revai.review.gutter")
local render = require("revai.review.render")
local syntax = require("revai.review.syntax")

local M = {}

local VIEWS = { "diff", "after", "before" }
local VIEW_TEXT = {
  diff = "red, green and yellow rows",
  after = "new code, no colours",
  before = "old code, no colours, read only",
}
local DEBOUNCE_MS = 80

local state = {
  on = false,
  view = "diff",
  pin = nil, -- one block with a view of its own: { buf, old_start, new_start, kind, view }
  opts = { threshold = 0.5, tree = true },
  bufs = {}, -- buf -> { base, old_syntax, blocks, current_id, warned }
  timers = {}, -- buf -> uv timer of the pending recompute
}

local function reviewable(buf)
  return vim.api.nvim_buf_is_valid(buf) and vim.bo[buf].buftype == "" and vim.api.nvim_buf_get_name(buf) ~= ""
end

local function windows_of(buf)
  return vim.fn.win_findbuf(buf)
end

local function pick_win(buf)
  local cur = vim.api.nvim_get_current_win()
  if vim.api.nvim_win_get_buf(cur) == buf then
    return cur
  end
  return windows_of(buf)[1]
end

local apply_view -- defined below

local function pin_of(buf)
  return state.pin and state.pin.buf == buf and state.pin or nil
end

local function same_block(pin, b)
  return pin.old_start == b.old_start and pin.new_start == b.new_start and pin.kind == b.kind
end

--- What the status line shows: the view of the file, or "block <view>" while a block has its own.
local function show_status()
  vim.g.revai_review_view = state.pin and ("block " .. state.pin.view) or state.view
end

local function clear_pin(buf)
  state.pin = nil
  if state.on then
    show_status()
  end
  if buf then
    apply_view(buf)
  end
end

local function load_base(buf, e)
  local path = vim.api.nvim_buf_get_name(buf)
  local lines, why = base.lines(path)
  if lines == nil then
    e.base, e.old_syntax = nil, nil
    if not e.warned then
      e.warned = true
      local text = why == "ref" and ("revai review: %s is not a branch, tag or commit in this repo"):format(base.ref())
        or "revai review: not in a git repo"
      vim.notify(text, vim.log.levels.WARN)
    end
    return
  end
  e.warned = nil
  e.base = lines
  e.old_syntax = syntax.highlighter(lines, syntax.lang_for(path))
end

local function recompute(buf)
  local e = state.bufs[buf]
  if not e then
    return
  end
  if e.base then
    e.blocks = blocks.compute(e.base, vim.api.nvim_buf_get_lines(buf, 0, -1, false), { threshold = state.opts.threshold })
  else
    e.blocks = {}
  end
  e.tick = vim.api.nvim_buf_get_changedtick(buf)
  -- A pinned block that is gone (the text changed) goes back to the view of the file.
  local pin = pin_of(buf)
  if pin and not vim.iter(e.blocks):any(function(b)
    return same_block(pin, b)
  end) then
    clear_pin(buf)
  end
  local win = pick_win(buf)
  if win then
    local b = blocks.current(e.blocks, vim.api.nvim_win_get_cursor(win)[1])
    e.current_id = b and b.id or nil
  end
end

local function redraw(buf)
  local e = state.bufs[buf]
  local win = e and pick_win(buf)
  if not win then
    return
  end
  -- The rows must match the text now, not the text of the last pause.
  if e.tick ~= vim.api.nvim_buf_get_changedtick(buf) then
    recompute(buf)
  end
  render.draw({
    buf = buf,
    win = win,
    blocks = e.blocks,
    view = state.view,
    pin = pin_of(buf),
    current = e.current_id,
    old_syntax = e.old_syntax,
  })
end

--- The before view is read only, and hides lines. Other views undo that.
--- It counts when the whole file is in it, and when the pinned block of this buffer is.
apply_view = function(buf)
  local pin = pin_of(buf)
  local before = state.view == "before" or (pin ~= nil and pin.view == "before")
  if before then
    if vim.b[buf].revai_review_modifiable == nil then
      vim.b[buf].revai_review_modifiable = vim.bo[buf].modifiable and 1 or 0
    end
    vim.bo[buf].modifiable = false
  else
    local saved = vim.b[buf].revai_review_modifiable
    if saved ~= nil then
      vim.bo[buf].modifiable = saved == 1
      vim.b[buf].revai_review_modifiable = nil
    end
  end
  for _, w in ipairs(windows_of(buf)) do
    gutter.conceal(w, before)
  end
end

local function attach(buf)
  if not reviewable(buf) then
    return
  end
  if not state.bufs[buf] then
    state.bufs[buf] = { blocks = {} }
    load_base(buf, state.bufs[buf])
    recompute(buf)
  end
  for _, w in ipairs(windows_of(buf)) do
    gutter.attach(w)
  end
  apply_view(buf)
  redraw(buf)
end

local function cancel_timer(buf)
  local t = state.timers[buf]
  if t then
    pcall(function()
      t:stop()
      t:close()
    end)
    state.timers[buf] = nil
  end
end

local function debounce(buf, fn)
  cancel_timer(buf)
  state.timers[buf] = vim.defer_fn(function()
    state.timers[buf] = nil
    fn()
  end, DEBOUNCE_MS)
end

--- The list of changed files (neo-tree git status), when neo-tree is installed.
local function tree(open)
  if state.opts.tree and vim.fn.exists(":Neotree") == 2 then
    pcall(vim.cmd, open and "Neotree show git_status" or "Neotree close")
  end
end

local function create_autocmds()
  local group = vim.api.nvim_create_augroup("RevaiReview", { clear = true })
  local function au(events, cb)
    vim.api.nvim_create_autocmd(events, { group = group, callback = cb })
  end

  au({ "BufWinEnter", "WinEnter" }, function(a)
    if reviewable(a.buf) then
      attach(a.buf)
    else
      gutter.detach(vim.api.nvim_get_current_win())
    end
  end)

  au({ "TextChanged", "TextChangedI", "FileChangedShellPost", "BufReadPost" }, function(a)
    if not state.bufs[a.buf] then
      return
    end
    local reload = a.event == "BufReadPost" or a.event == "FileChangedShellPost"
    -- Typing puts a pinned block back in the diff at once.
    if (a.event == "TextChanged" or a.event == "TextChangedI") and pin_of(a.buf) then
      clear_pin(a.buf)
    end
    debounce(a.buf, function()
      local e = state.bufs[a.buf]
      if not (state.on and e and vim.api.nvim_buf_is_valid(a.buf)) then
        return
      end
      if reload then
        load_base(a.buf, e)
      end
      recompute(a.buf)
      redraw(a.buf)
    end)
  end)

  au({ "CursorMoved", "CursorMovedI" }, function(a)
    local e = state.bufs[a.buf]
    if not e then
      return
    end
    local b = blocks.current(e.blocks, vim.api.nvim_win_get_cursor(0)[1])
    local id = b and b.id or nil
    if id ~= e.current_id then
      e.current_id = id
      redraw(a.buf)
    end
  end)

  au("WinResized", function()
    for buf in pairs(state.bufs) do
      redraw(buf)
    end
  end)

  au({ "FocusGained", "BufWritePost" }, function(a)
    local targets = a.event == "FocusGained" and vim.tbl_keys(state.bufs) or { a.buf }
    for _, buf in ipairs(targets) do
      local e = state.bufs[buf]
      if e and vim.api.nvim_buf_is_valid(buf) then
        load_base(buf, e)
        recompute(buf)
        redraw(buf)
      end
    end
  end)

  au({ "BufWipeout", "BufDelete" }, function(a)
    cancel_timer(a.buf)
    state.bufs[a.buf] = nil
  end)
end

function M.is_on()
  return state.on
end

function M.view()
  return state.view
end

--- The blocks of a buffer (empty when it is not reviewed).
---@param buf? integer
---@return RevaiBlock[]
function M.blocks(buf)
  local e = state.bufs[buf or vim.api.nvim_get_current_buf()]
  return e and e.blocks or {}
end

function M.enable()
  if state.on then
    return
  end
  state.on = true
  state.view = "diff"
  vim.g.revai_review_view = "diff"
  require("revai.review.scope").refresh_status()
  colors.setup()
  create_autocmds()
  for _, w in ipairs(vim.api.nvim_list_wins()) do
    attach(vim.api.nvim_win_get_buf(w))
  end
  tree(true)
end

function M.disable()
  if not state.on then
    return
  end
  state.on = false
  state.pin = nil
  pcall(vim.api.nvim_del_augroup_by_name, "RevaiReview")
  for buf in pairs(state.timers) do
    cancel_timer(buf)
  end
  local was = state.view
  state.view = "diff"
  for buf in pairs(state.bufs) do
    if vim.api.nvim_buf_is_valid(buf) then
      render.clear(buf)
      gutter.set_bars(buf, {})
      apply_view(buf) -- puts `modifiable` back
    end
  end
  state.view = was
  state.bufs = {}
  vim.g.revai_review_view = nil
  base.set(nil)
  vim.g.revai_review_base = nil
  vim.g.revai_review_muted = nil
  for _, w in ipairs(vim.api.nvim_list_wins()) do
    gutter.detach(w)
  end
  tree(false)
end

function M.toggle()
  if state.on then
    M.disable()
  else
    M.enable()
  end
end

---@param view string "diff" | "after" | "before"
function M.set_view(view)
  if not vim.tbl_contains(VIEWS, view) then
    vim.notify("revai review: unknown view " .. tostring(view), vim.log.levels.ERROR)
    return
  end
  if not state.on then
    M.enable()
  end
  state.pin = nil -- a view of the whole file replaces the view of one block
  state.view = view
  vim.g.revai_review_view = view
  for buf in pairs(state.bufs) do
    if vim.api.nvim_buf_is_valid(buf) then
      apply_view(buf)
      redraw(buf)
    end
  end
  vim.notify(("revai review: %s view (%s)"):format(view, VIEW_TEXT[view]), vim.log.levels.INFO)
end

--- Turn the block under the cursor to the next view: diff, after, before, and back.
--- Only that block changes. It keeps its view while the cursor moves, until another
--- block is turned, the whole file gets a view, or the text is edited.
function M.cycle_block()
  if not state.on then
    M.enable()
    return
  end
  local buf = vim.api.nvim_get_current_buf()
  local e = state.bufs[buf]
  if not e then
    vim.notify("revai review: this buffer is not reviewed", vim.log.levels.INFO)
    return
  end
  if e.tick ~= vim.api.nvim_buf_get_changedtick(buf) then
    recompute(buf)
  end
  local b = blocks.current(e.blocks, vim.api.nvim_win_get_cursor(0)[1])
  if not b then
    vim.notify("revai review: no changed block here", vim.log.levels.INFO)
    return
  end
  local old = state.pin
  local current = (old and old.buf == buf and same_block(old, b)) and old.view or state.view
  local next_view = state.view
  for i, v in ipairs(VIEWS) do
    if v == current then
      next_view = VIEWS[i % #VIEWS + 1]
    end
  end
  if next_view == state.view then
    state.pin = nil
  else
    state.pin = { buf = buf, old_start = b.old_start, new_start = b.new_start, kind = b.kind, view = next_view }
  end
  show_status()
  for _, target in ipairs(old and old.buf ~= buf and { old.buf, buf } or { buf }) do
    if state.bufs[target] and vim.api.nvim_buf_is_valid(target) then
      apply_view(target)
      redraw(target)
    end
  end
  vim.notify(
    state.pin and ("revai review: this block, %s view (%s)"):format(next_view, VIEW_TEXT[next_view])
      or ("revai review: this block follows the file again (%s view)"):format(state.view),
    vim.log.levels.INFO
  )
end

--- Compare with a branch, a tag or a commit instead of `HEAD`. nil goes back to `HEAD`.
--- A name like `main` means the point where this branch left it, as a pull request shows.
---@param ref? string
function M.set_base(ref)
  local ok, err = base.set(ref)
  if not ok then
    vim.notify(err, vim.log.levels.ERROR)
    return
  end
  local name = base.ref()
  vim.g.revai_review_base = name ~= "HEAD" and name or nil
  if state.on then
    M.refresh()
  elseif ref and ref ~= "" then
    M.enable()
  end
  vim.notify(
    name == "HEAD" and "revai review: comparing with HEAD"
      or ("revai review: comparing with %s (where this branch left it, plus unsaved edits)"):format(name),
    vim.log.levels.INFO
  )
end

function M.cycle()
  if not state.on then
    M.enable()
    return
  end
  for i, v in ipairs(VIEWS) do
    if v == state.view then
      M.set_view(VIEWS[i % #VIEWS + 1])
      return
    end
  end
end

--- Read the old text again, recompute and redraw one buffer (default: all).
---@param buf? integer
function M.refresh(buf)
  local targets = buf and { buf } or vim.tbl_keys(state.bufs)
  for _, b in ipairs(targets) do
    local e = state.bufs[b]
    if e and vim.api.nvim_buf_is_valid(b) then
      load_base(b, e)
      recompute(b)
      redraw(b)
    end
  end
end

---@param opts? { keys?: boolean, threshold?: number, tree?: boolean }
function M.setup(opts)
  opts = opts or {}
  if opts.tree ~= nil then
    state.opts.tree = opts.tree
  end
  if opts.threshold then
    state.opts.threshold = opts.threshold
  end
  colors.setup()
  if opts.keys ~= false then
    vim.keymap.set("n", "<leader>gm", M.toggle, { desc = "Review mode on or off" })
    vim.keymap.set("n", "<leader>gb", M.cycle_block, { desc = "Review view of the block under the cursor: after, before, diff" })
    vim.keymap.set("n", "<leader>gB", M.cycle, { desc = "Review view of the whole file: diff, after, before" })
    vim.keymap.set("n", "<leader>gc", function()
      require("revai.review.scope_ui").open()
    end, { desc = "Review scope: choose the folders the jump keys cover" })
    vim.keymap.set("n", "<leader>j", function()
      require("revai.review.walk").go("next")
    end, { desc = "Next changed block, in all files" })
    vim.keymap.set("n", "<leader>k", function()
      require("revai.review.walk").go("prev")
    end, { desc = "Previous changed block, in all files" })
  end
end

return M
