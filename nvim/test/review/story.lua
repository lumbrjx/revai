local H = require("helper")
vim.g.mapleader = " "
vim.cmd("runtime plugin/revai.lua")
local story = require("revai.story")
local store = require("revai.notes.store")
require("revai.review.colors").setup()

local msgs = {}
vim.notify = function(msg)
  msgs[#msgs + 1] = msg
end
local function said(text)
  for _, m in ipairs(msgs) do
    if m:find(text, 1, true) then
      return true
    end
  end
  return false
end
local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end
local function lines_of(prefix, n)
  local l = {}
  for i = 1, n do
    l[i] = prefix .. i
  end
  return l
end

local repo = vim.fn.tempname()
vim.fn.mkdir(repo .. "/src", "p")
sh(repo, "init", "-q")
vim.fn.writefile(lines_of("buf", 60), repo .. "/src/buf.c")
vim.fn.writefile(lines_of("up", 20), repo .. "/src/upload.c")
local root = store.root(repo)
local notes_dir = root .. "/.revai/notes"
vim.fn.mkdir(notes_dir, "p")
vim.fn.writefile(vim.fn.readfile(vim.fn.getcwd() .. "/agent/skills/revai/example.json"), notes_dir .. "/a3f9.json")

local function story_marks(buf)
  local out = {}
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, vim.api.nvim_create_namespace("revai_story"), 0, -1, { details = true })) do
    out[#out + 1] = { row = m[2], d = m[4] }
  end
  return out
end
local function rows_text(mark)
  local out = {}
  for _, row in ipairs(mark.d.virt_lines or {}) do
    local t = {}
    for _, c in ipairs(row) do
      t[#t + 1] = c[1]
    end
    out[#out + 1] = table.concat(t)
  end
  return out
end
local function virt(buf)
  for _, m in ipairs(story_marks(buf)) do
    if m.d.virt_lines then
      return m
    end
  end
end
local function cur()
  return vim.fn.fnamemodify(vim.api.nvim_buf_get_name(0), ":t"), vim.fn.line(".")
end

-- ===== start =====
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/src/upload.c"))
H.check("not started: status is nil", story.status() == nil and not story.is_on())
local started = story.start()
local f, l = cur()
H.check("start: opens the first step", started == true and f == "buf.c" and l == 40, { started, f, l })
local v = virt(0)
local rows = v and rows_text(v) or {}
H.check("start: the reason hangs above the first line of the step", v and v.row == 39 and v.d.virt_lines_above == true, v)
H.check("start: step header and reason text", rows[1] and rows[1]:find("Step 1 of 2", 1, true) ~= nil and table.concat(rows, " "):find("Big chunks could overflow", 1, true) ~= nil, rows)
H.check("start: the what line is shown", table.concat(rows, "\n"):find("what: buf_copy returns -1", 1, true) ~= nil, rows)
local nh = 0
for _, m in ipairs(story_marks(0)) do
  if m.d.number_hl_group == "RevaiStoryBar" then
    nh = nh + 1
  end
end
H.check("start: the lines of the step get the bar colour on their number", nh == 1, nh)
H.check("start: status in the function and in the global", story.status() == "1 of 2" and vim.g.revai_story_status == "1 of 2", { story.status(), vim.g.revai_story_status })
local first_buf = vim.api.nvim_get_current_buf()

-- ===== next, prev =====
story.next()
f, l = cur()
H.check("next: the second step", f == "upload.c" and l == 12 and story.status() == "2 of 2", { f, l, story.status() })
H.check("next: the old marks are gone", #story_marks(first_buf) == 0)
msgs = {}
story.next()
H.check("next at the end says last step", said("last step") and story.status() == "2 of 2", msgs)
story.prev()
f, l = cur()
H.check("prev: back to the first step", f == "buf.c" and l == 40)
msgs = {}
story.prev()
H.check("prev at the start says first step", said("first step"), msgs)
story.goto_step(99)
story.goto_step(0)
H.check("goto_step out of range does nothing", story.status() == "1 of 2")

-- ===== mark =====
story.mark()
H.check("mark: moves on to the next step", story.status() == "2 of 2", story.status())
local saved = root .. "/.revai/review/story-a3f9.json"
H.check("mark: saved in the review folder", vim.fn.filereadable(saved) == 1 and vim.fn.join(vim.fn.readfile(saved), ""):find("1", 1, true) ~= nil, saved)
story.prev()
rows = rows_text(virt(0))
H.check("mark: the reviewed step shows a check", rows[1]:find("✓", 1, true) ~= nil and story.status() == "1 of 2 ✓", { rows, story.status() })
story.stop()
H.check("stop: marks and status are gone", #story_marks(vim.api.nvim_get_current_buf()) == 0 and story.status() == nil and vim.g.revai_story_status == nil and not story.is_on())
story.start()
H.check("a new start remembers the reviewed step", story.status() == "1 of 2 ✓", story.status())
msgs = {}
story.next()
story.mark()
H.check("mark at the last step says all steps seen", said("all steps seen") and story.status() == "2 of 2 ✓", { msgs, story.status() })

-- ===== toggle and commands =====
story.toggle()
H.check("toggle ends the walk", not story.is_on())
story.toggle()
H.check("toggle starts it again", story.is_on())
vim.cmd("RevaiStory next")
H.check(":RevaiStory next", story.status() == "2 of 2" or story.status() == "2 of 2 ✓", story.status())
vim.cmd("RevaiStory stop")
H.check(":RevaiStory stop", not story.is_on())
msgs = {}
local okc = pcall(vim.cmd, "RevaiStory nonsense")
H.check(":RevaiStory with a bad argument reports and does not throw", okc and said("nonsense"), msgs)
vim.cmd("RevaiStory start a3f9")
H.check(":RevaiStory start with an id", story.is_on())
story.stop()

-- ===== wrapping and narrow windows =====
local function write_story(id, steps)
  vim.fn.writefile({ vim.json.encode({ id = id, created = "2026-12-31T00:00:00Z", story = steps }) }, notes_dir .. "/" .. id .. ".json")
end
local long = string.rep("word ", 60)
write_story("wide", { { file = "src/buf.c", lines = { 5, 6 }, why = long } })
story.start("wide")
rows = rows_text(virt(0))
local widest = 0
for _, r in ipairs(rows) do
  widest = math.max(widest, vim.fn.strdisplaywidth(r))
end
H.check("a long reason wraps to 78 columns plus the prefix", #rows > 3 and widest <= 80, { #rows, widest })
story.stop()
vim.cmd("vsplit")
vim.api.nvim_win_set_width(0, 30)
local ok, err = pcall(story.start, "wide")
H.check("a narrow window draws without error", ok, err)
story.stop()
vim.cmd("only")

-- ===== bad data =====
write_story("missing", { { file = "src/missing.c", lines = { 1, 2 }, why = "gone" }, { file = "src/upload.c", lines = { 3, 3 }, why = "fine" } })
msgs = {}
H.check("a missing file does not stop the walk", story.start("missing") == true and said("file not found: src/missing.c") and story.status() == "1 of 2", { msgs, story.status() })
story.next()
f, l = cur()
H.check("the walk goes on after a missing file", f == "upload.c" and l == 3)
story.stop()

write_story("outside", { { file = "../outside.c", lines = { 1, 1 }, why = "escape" } })
msgs = {}
H.check("a path that leaves the repo is not opened", story.start("outside") == true and said("file not found") and story.status() == "1 of 1", msgs)
story.stop()

write_story("past", { { file = "src/upload.c", lines = { 500, 600 }, why = "past the end" } })
story.start("past")
f, l = cur()
H.check("lines past the end of the file are clamped", f == "upload.c" and l == 20, { f, l })
story.stop()

write_story("empty", {})
msgs = {}
H.check("a story with no steps", story.start("empty") == false and said("revai story: story has no steps"), msgs)
vim.fn.writefile({ "{ broken" }, notes_dir .. "/broken.json")
msgs = {}
H.check("broken notes", story.start("broken") == false and said("cannot read notes"), msgs)
msgs = {}
H.check("an unknown id", story.start("nosuchid") == false and said("revai story: no notes found"), msgs)
local bare = vim.fn.tempname()
vim.fn.mkdir(bare, "p")
vim.fn.writefile({ "x" }, bare .. "/x.c")
vim.cmd("edit " .. vim.fn.fnameescape(bare .. "/x.c"))
msgs = {}
H.check("outside a repo", story.start() == false and said("not in a git repo"), msgs)
write_story("skipper", { { file = "src/buf.c", lines = { 1, 1 }, why = "ok" }, { why = "no file" } })
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/src/buf.c"))
msgs = {}
story.start("skipper")
H.check("skipped steps are reported", said("1 steps skipped") or said("1 step skipped"), msgs)
story.stop()

-- ===== keys =====
pcall(vim.keymap.del, "n", "<leader>vw")
story.setup({ keys = false })
H.check("keys = false maps nothing", vim.fn.maparg("<leader>vw", "n") == "")
story.setup({ keys = true })
H.check("setup maps the walk keys", vim.fn.maparg("<leader>vw", "n") ~= "" and vim.fn.maparg("<leader>vj", "n") ~= "" and vim.fn.maparg("<leader>vk", "n") ~= "" and vim.fn.maparg("<leader>vr", "n") ~= "")

-- ===== started from a window that is not a file, like the agent's terminal =====
story.stop()
vim.cmd("silent! only")
local old_cwd = vim.fn.getcwd()
vim.cmd("cd " .. vim.fn.fnameescape(repo))
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/src/upload.c"))
local code_win = vim.api.nvim_get_current_win()
vim.cmd("botright vnew")
vim.bo.buftype = "nofile"
local side_win, side_buf = vim.api.nvim_get_current_win(), vim.api.nvim_get_current_buf()
story.start("a3f9")
H.check("side window: it keeps its buffer", vim.api.nvim_win_get_buf(side_win) == side_buf)
H.check("side window: the step opens in the code window", vim.api.nvim_get_current_win() == code_win and vim.bo.buftype == "", vim.api.nvim_buf_get_name(0))
story.stop()
vim.api.nvim_set_current_win(side_win)
vim.cmd("only")
story.start("a3f9")
H.check("only a side window: a new window is made for the code", vim.api.nvim_win_get_buf(side_win) == side_buf and vim.api.nvim_get_current_win() ~= side_win and vim.bo.buftype == "")
story.stop()
vim.cmd("silent! only")
vim.cmd("cd " .. vim.fn.fnameescape(old_cwd))
