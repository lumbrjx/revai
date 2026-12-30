-- Walk through the story of the revai notes, step by step, in the real files.
local data = require("revai.story.data")
local store = require("revai.notes.store")

local M = {}

local ns = vim.api.nvim_create_namespace("revai_story")

M.opts = { panel = true } -- panel: show the side panel with the walk

---@type { root: string, story: table, index: integer, reviewed: table<integer, boolean> } | nil
local state

local function warn(msg)
  vim.notify("revai story: " .. msg, vim.log.levels.WARN)
end

--- Break text into lines of at most `width` columns. Long words are cut.
local function wrap(text, width)
  local lines = {}
  for para in (text .. "\n"):gmatch("(.-)\n") do
    local cur = ""
    for word in para:gmatch("%S+") do
      while vim.fn.strdisplaywidth(word) > width do
        if cur ~= "" then
          lines[#lines + 1] = cur
          cur = ""
        end
        lines[#lines + 1] = vim.fn.strcharpart(word, 0, width)
        word = vim.fn.strcharpart(word, width)
      end
      if cur == "" then
        cur = word
      elseif vim.fn.strdisplaywidth(cur) + 1 + vim.fn.strdisplaywidth(word) <= width then
        cur = cur .. " " .. word
      else
        lines[#lines + 1] = cur
        cur = word
      end
    end
    if cur ~= "" then
      lines[#lines + 1] = cur
    end
  end
  if #lines == 0 then
    lines = { "" }
  end
  return lines
end

--- Status text for the status line: "7 of 19", with " ✓" when the step is reviewed.
---@return string | nil
function M.status()
  if not state then
    return nil
  end
  return ("%d of %d"):format(state.index, #state.story.steps) .. (state.reviewed[state.index] and " ✓" or "")
end

local function update_status()
  vim.g.revai_story_status = M.status()
end

--- What the story map needs: steps, links, marks, and which step the walk is on.
--- Marks: the current step is "now" ("now_done" when it is also reviewed), other steps marked as
--- reviewed are "done", the rest are "later".
---@return table | nil
function M.map_data()
  if not state then
    return nil
  end
  local steps, whys, marks = {}, {}, {}
  for i, st in ipairs(state.story.steps) do
    steps[i] = { path = st.file, first = st.first, last = st.last, text = (st.what and st.what:match("%S")) and st.what or st.why }
    whys[i] = st.why
    if i == state.index then
      marks[i] = state.reviewed[i] and "now_done" or "now"
    else
      marks[i] = state.reviewed[i] and "done" or "later"
    end
  end
  local links, from_agent = require("revai.story.map").resolve_links(#steps, state.story.links, whys)
  return { steps = steps, links = links, marks = marks, index = state.index, from_agent = from_agent, title = state.story.title }
end

local function clear_marks()
  for _, b in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_valid(b) then
      vim.api.nvim_buf_clear_namespace(b, ns, 0, -1)
    end
  end
end

local function step_rows(win, step, i, n, reviewed)
  local width = math.min(78, math.max(10, vim.api.nvim_win_get_width(win) - 6))
  local rows = {
    { { "▎ ", "RevaiStoryBar" }, { ("Step %d of %d"):format(i, n) .. (reviewed and " ✓" or ""), "RevaiStoryWhy" } },
  }
  for _, l in ipairs(wrap(step.why, width)) do
    rows[#rows + 1] = { { "▎ ", "RevaiStoryBar" }, { l, "RevaiStoryWhy" } }
  end
  if step.what then
    for k, l in ipairs(wrap(step.what, width - 6)) do
      rows[#rows + 1] = { { "▎ ", "RevaiStoryBar" }, { (k == 1 and "what: " or "      ") .. l, "RevaiStoryWhat" } }
    end
  end
  return rows
end

local function draw(buf, win, step)
  vim.api.nvim_buf_clear_namespace(buf, ns, 0, -1)
  local lc = vim.api.nvim_buf_line_count(buf)
  local first, last = math.min(step.first, lc), math.min(step.last, lc)
  vim.api.nvim_buf_set_extmark(buf, ns, first - 1, 0, {
    virt_lines = step_rows(win, step, state.index, #state.story.steps, state.reviewed[state.index]),
    virt_lines_above = true,
  })
  for r = first, last do
    vim.api.nvim_buf_set_extmark(buf, ns, r - 1, 0, { number_hl_group = "RevaiStoryBar" })
  end
end

--- The absolute path of a step's file, or nil when it is missing or outside the repo.
local function step_path(step)
  local path = vim.fs.normalize(state.root .. "/" .. step.file)
  if path:sub(1, #state.root + 1) ~= state.root .. "/" or vim.fn.filereadable(path) == 0 then
    return nil
  end
  return path
end

local function show(i)
  state.index = i
  if state.saved_at ~= i then
    state.saved_at = i
    data.set_position(state.root, state.story.id, i) -- the next session continues here
  end
  clear_marks()
  update_status()
  require("revai.story.panel").refresh()
  local step = state.story.steps[i]
  local path = step_path(step)
  if not path then
    warn(("step %d: file not found: %s"):format(i, step.file))
    return
  end
  -- Never open the code over the agent's terminal, a side panel or a float.
  if vim.bo.buftype ~= "" or vim.api.nvim_win_get_config(0).relative ~= "" then
    local w = require("revai.story.panel").code_window()
    if w then
      vim.api.nvim_set_current_win(w)
    else
      vim.cmd("topleft vnew")
    end
  end
  if vim.fn.fnamemodify(vim.api.nvim_buf_get_name(0), ":p") ~= path then
    vim.cmd("edit " .. vim.fn.fnameescape(path))
  end
  local buf, win = vim.api.nvim_get_current_buf(), vim.api.nvim_get_current_win()
  vim.api.nvim_win_set_cursor(win, { math.min(step.first, vim.api.nvim_buf_line_count(buf)), 0 })
  vim.cmd("normal! zz")
  draw(buf, win, step)
end

---@return boolean
function M.is_on()
  return state ~= nil
end

--- Start the walk on the newest notes (or the notes with this id).
---@param id? string
---@return boolean
function M.start(id)
  local buf = vim.api.nvim_get_current_buf()
  local name = vim.api.nvim_buf_get_name(buf)
  -- A file buffer decides the repo. Only a buffer that is not a file falls back to the working directory.
  local root
  if name ~= "" and vim.bo[buf].buftype == "" then
    root = store.root(name)
  else
    root = store.root(vim.fn.getcwd())
  end
  if not root then
    warn("not in a git repo")
    return false
  end
  local path, err = data.find(root, id)
  if not path then
    warn(err or "no notes found")
    return false
  end
  local story, lerr = data.load(path)
  if not story then
    warn(lerr or "cannot read notes")
    return false
  end
  if #story.steps == 0 then
    warn("story has no steps")
    return false
  end
  if story.skipped > 0 then
    warn(("%d steps skipped"):format(story.skipped))
  end
  M.stop()
  -- Continue where the owner left off. With no saved position: the first step not reviewed yet
  -- (step 1 when all are reviewed).
  local saved = data.state(root, story.id)
  local first = saved.at
  if not first or first > #story.steps then
    first = 1
    for i = 1, #story.steps do
      if not saved.reviewed[i] then
        first = i
        break
      end
    end
  end
  state = { root = root, story = story, index = first, reviewed = saved.reviewed, saved_at = saved.at }
  local group = vim.api.nvim_create_augroup("RevaiStory", { clear = true })
  vim.api.nvim_create_autocmd("BufEnter", {
    group = group,
    callback = function(a)
      if not state then
        return
      end
      local step = state.story.steps[state.index]
      if step and step_path(step) == vim.fn.fnamemodify(vim.api.nvim_buf_get_name(a.buf), ":p") then
        draw(a.buf, vim.api.nvim_get_current_win(), step)
      end
    end,
  })
  show(first)
  if first > 1 then
    vim.notify(("revai story: continuing at step %d of %d"):format(first, #story.steps), vim.log.levels.INFO)
  end
  if M.opts.panel then
    require("revai.story.panel").open()
  end
  return true
end

function M.stop()
  if not state then
    return
  end
  state = nil
  require("revai.story.panel").close()
  pcall(vim.api.nvim_del_augroup_by_name, "RevaiStory")
  clear_marks()
  vim.g.revai_story_status = nil
end

function M.toggle()
  if state then
    M.stop()
  else
    M.start()
  end
end

---@param n integer
function M.goto_step(n)
  if state and n >= 1 and n <= #state.story.steps then
    show(n)
  end
end

function M.next()
  if not state then
    warn("not started")
    return
  end
  if state.index >= #state.story.steps then
    warn("last step")
    return
  end
  show(state.index + 1)
end

function M.prev()
  if not state then
    warn("not started")
    return
  end
  if state.index <= 1 then
    warn("first step")
    return
  end
  show(state.index - 1)
end

--- Mark the current step as reviewed and go to the next one.
function M.mark()
  if not state then
    warn("not started")
    return
  end
  local i = state.index
  state.reviewed[i] = true
  data.set_reviewed(state.root, state.story.id, i, true)
  if i < #state.story.steps then
    show(i + 1)
  else
    show(i)
    warn("all steps seen")
  end
end

---@param opts? { keys?: boolean, panel?: boolean }
function M.setup(opts)
  opts = opts or {}
  if opts.panel ~= nil then
    M.opts.panel = opts.panel
  end
  if opts.keys ~= false then
    vim.keymap.set("n", "<leader>vw", M.toggle, { desc = "Story walk on or off" })
    vim.keymap.set("n", "<leader>vj", M.next, { desc = "Story: next step" })
    vim.keymap.set("n", "<leader>vk", M.prev, { desc = "Story: previous step" })
    vim.keymap.set("n", "<leader>vr", M.mark, { desc = "Story: mark reviewed and go on" })
    vim.keymap.set("n", "<leader>vm", function()
      require("revai.story.panel").toggle()
    end, { desc = "Story map: side panel on or off" })
    vim.keymap.set("n", "<leader>vM", function()
      require("revai.story.panel").graph()
    end, { desc = "Story map: the whole story as a graph in a float" })
    vim.keymap.set("n", "<leader>vt", function()
      require("revai.story.panel").graph("tree")
    end, { desc = "Story map: the whole story as a tree in a float" })
  end
end

return M
