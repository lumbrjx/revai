-- The story map in Neovim: the side panel (tree) that follows the walk, and the graph float.
local H = require("helper")
vim.g.mapleader = " "
vim.cmd("runtime plugin/revai.lua")
local story = require("revai.story")
local panel = require("revai.story.panel")
local data = require("revai.story.data")
local store = require("revai.notes.store")
require("revai.review.colors").setup()
story.setup({ keys = true })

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
local function write_notes(root, id, obj)
  vim.fn.mkdir(root .. "/.revai/notes", "p")
  vim.fn.writefile({ vim.json.encode(obj) }, root .. "/.revai/notes/" .. id .. ".json")
end

local repo = vim.fn.tempname()
vim.fn.mkdir(repo .. "/src", "p")
sh(repo, "init", "-q")
vim.fn.writefile(lines_of("a", 30), repo .. "/src/a.c")
vim.fn.writefile(lines_of("b", 30), repo .. "/src/b.c")
vim.fn.writefile(lines_of("r", 30), repo .. "/README.md")
local root = store.root(repo)
local STEPS = {
  { file = "src/a.c", lines = { 3, 9 }, why = "adds the helper", what = "helper adds x" },
  { file = "src/b.c", lines = { 4, 4 }, why = "uses the helper" },
  { file = "README.md", lines = { 1, 2 }, why = "docs describe it" },
}
write_notes(root, "m1", { title = "t", why = "w", story = STEPS, links = { { from = 1, to = 2, why = "b calls a" }, { from = 2, to = 3, why = "docs describe b" } } })
write_notes(root, "m2", { title = "t", why = "w", story = STEPS }) -- no links key

local function wins_of(filetype, floating)
  local out = {}
  for _, w in ipairs(vim.api.nvim_list_wins()) do
    local b = vim.api.nvim_win_get_buf(w)
    if vim.bo[b].filetype == filetype and (vim.api.nvim_win_get_config(w).relative ~= "") == floating then
      out[#out + 1] = w
    end
  end
  return out
end
local function side()
  return wins_of("revai-map", false)[1]
end
local function floating()
  return wins_of("revai-map", true)[1]
end
local function text_of(win)
  return table.concat(vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(win), 0, -1, false), "\n")
end
local function marks_of(win, group)
  local n = 0
  local buf = vim.api.nvim_win_get_buf(win)
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, vim.api.nvim_create_namespace("revai_story_map"), 0, -1, { details = true })) do
    if m[4].hl_group == group then
      n = n + 1
    end
  end
  return n
end
local function reset()
  story.stop()
  vim.cmd("silent! only!")
  vim.cmd("enew!")
  -- the walk saves its position: every section starts from a clean slate
  for _, id in ipairs({ "m1", "m2" }) do
    os.remove(root .. "/.revai/review/story-" .. id .. ".json")
  end
end
local function open_code()
  vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/src/a.c"))
end

-- the notes: links
local loaded = data.load(root .. "/.revai/notes/m1.json")
H.check("data: the links of the notes are read", loaded and #loaded.links == 2 and loaded.links[1].from == 1 and loaded.links[1].to == 2 and loaded.links[1].why == "b calls a", loaded and loaded.links)
H.check("data: no links key gives nil, so the map is a chain", data.load(root .. "/.revai/notes/m2.json").links == nil)
write_notes(root, "m3", { story = STEPS, links = { { from = 1, to = 2 }, { from = "x", to = 2 }, { from = 0, to = 2 }, "junk" } })
local lenient = data.load(root .. "/.revai/notes/m3.json")
H.check("data: a bad link is left out, the others stay, a missing why is empty", #lenient.links == 1 and lenient.links[1].why == "", lenient.links)
write_notes(root, "m4", { story = vim.list_extend({ { file = "src/a.c" } }, STEPS), links = { { from = 1, to = 2 } } })
H.check("data: skipped steps change the numbers, so the links are not used", data.load(root .. "/.revai/notes/m4.json").links == nil)
write_notes(root, "m5", { story = STEPS, links = {} })
H.check("data: an empty list stays an empty list (the steps are independent)", #data.load(root .. "/.revai/notes/m5.json").links == 0 and data.load(root .. "/.revai/notes/m5.json").links ~= nil)

-- the side panel opens with the walk
open_code()
local code_win = vim.api.nvim_get_current_win()
story.start("m1")
local pw = side()
H.check("start: the side panel opens", pw ~= nil)
H.check("start: the cursor stays in the code", vim.api.nvim_get_current_win() == code_win and vim.api.nvim_buf_get_name(0):find("src/a.c", 1, true) ~= nil)
H.check("panel without a file browser: a narrow split on the far left", pw and vim.fn.win_screenpos(pw)[2] == 1 and vim.api.nvim_win_get_width(pw) == 38, pw and { vim.fn.win_screenpos(pw), vim.api.nvim_win_get_width(pw) })
H.check("panel: the window is plain (no numbers, no custom status column)", pw and vim.wo[pw].number == false and vim.wo[pw].statuscolumn == "" and vim.wo[pw].signcolumn == "no")
local t = pw and text_of(pw) or ""
H.check("panel: the current step has the arrow, the others are open circles", t:find("▶ 1  ", 1, true) and t:find("○ 2  ", 1, true) and t:find("○ 3  ", 1, true), t)
H.check("panel: the reason and the step text show under the step", t:find("↳ b calls a", 1, true) and t:find("lines 3 to 9", 1, true) and t:find("helper adds x", 1, true), t)
H.check("panel: the current step is lit", marks_of(pw, "RevaiMapNow") >= 1)
H.check("panel: the cursor sits on the current step", pw and vim.api.nvim_win_get_cursor(pw)[1] == 1)

-- it follows the walk
story.next()
t = text_of(pw)
H.check("next: the arrow moves to step 2", t:find("▶ 2  ", 1, true) and not t:find("▶ 1  ", 1, true), t)
H.check("next: the panel cursor follows", vim.api.nvim_buf_get_lines(0, 0, 1, false)[1] ~= nil and vim.api.nvim_win_get_cursor(pw)[1] > 1, vim.api.nvim_win_get_cursor(pw))
story.mark() -- step 2 reviewed, on to step 3
t = text_of(pw)
H.check("mark: a reviewed step gets a check, the walk goes on", t:find("✓ 2  ", 1, true) and t:find("▶ 3  ", 1, true), t)
H.check("mark: reviewed steps are lit", marks_of(pw, "RevaiMapDone") >= 1)
story.prev()
story.prev()
t = text_of(pw)
H.check("prev: back to step 1, step 2 keeps its check", t:find("▶ 1  ", 1, true) and t:find("✓ 2  ", 1, true), t)

-- keys in the panel
local function press(win, lhs)
  vim.api.nvim_set_current_win(win)
  vim.fn.maparg(lhs, "n", false, true).callback()
end
vim.api.nvim_win_set_cursor(pw, { 1, 0 })
press(pw, "j")
local row_j = vim.api.nvim_win_get_cursor(pw)[1]
H.check("panel j: to the next step, the walk does not move yet", row_j > 1 and story.status():find("^1 of 3") ~= nil and vim.api.nvim_get_current_win() == pw, { row_j, story.status() })
press(pw, "k")
H.check("panel k: back to the first step", vim.api.nvim_win_get_cursor(pw)[1] == 1)
press(pw, "j")
press(pw, "j")
press(pw, "<CR>")
H.check("panel Enter: goes to that step's code, in a code window", story.status():find("^3 of 3") ~= nil and vim.bo.buftype == "" and vim.api.nvim_buf_get_name(0):find("README.md", 1, true) ~= nil, { story.status(), vim.api.nvim_buf_get_name(0) })
H.check("panel Enter: the panel stays open and follows", side() ~= nil and text_of(side()):find("▶ 3  ", 1, true) ~= nil)
press(side(), "q")
H.check("panel q: closes the panel, the walk goes on", side() == nil and story.is_on())
story.toggle()
H.check("walk off: no panel left", not story.is_on() and side() == nil)
reset()

-- under the file browser
open_code()
vim.cmd("topleft vnew")
local browser = vim.api.nvim_get_current_win()
vim.bo.filetype = "neo-tree"
vim.api.nvim_win_set_width(browser, 30)
vim.cmd("wincmd l")
story.start("m1")
pw = side()
local bpos, ppos = vim.fn.win_screenpos(browser), pw and vim.fn.win_screenpos(pw)
H.check("panel with a file browser: under it, same column and width", pw and ppos[2] == bpos[2] and ppos[1] > bpos[1] and vim.api.nvim_win_get_width(pw) == 30, { bpos, ppos })
reset()

-- the option
story.setup({ keys = false, panel = false })
open_code()
story.start("m1")
H.check("option panel = false: the walk starts without the panel", side() == nil and story.is_on())
vim.fn.maparg("<leader>vm", "n", false, true).callback()
H.check("<leader>vm opens it", side() ~= nil)
vim.fn.maparg("<leader>vm", "n", false, true).callback()
H.check("<leader>vm again closes it", side() == nil)
reset()
story.setup({ keys = false, panel = true })
msgs = {}
panel.toggle()
H.check("toggle with no walk: says it is not started", said("not started") and side() == nil, msgs)
msgs = {}
panel.graph()
H.check("graph with no walk: says it is not started", said("not started") and floating() == nil, msgs)

-- closing the window by hand
open_code()
story.start("m1")
vim.api.nvim_win_close(side(), true)
local ok = pcall(story.next)
H.check("a panel closed by hand: the walk goes on, nothing reopens", ok and side() == nil and story.status():find("^2 of 3") ~= nil)
reset()

-- the graph float
vim.o.columns, vim.o.lines = 120, 40
open_code()
story.start("m1")
vim.fn.maparg("<leader>vM", "n", false, true).callback()
local fw = floating()
H.check("graph: opens a float with the picture", fw ~= nil and text_of(fw):find("┌", 1, true) ~= nil and text_of(fw):find("▼", 1, true) ~= nil, fw and text_of(fw))
H.check("graph: the current step's box is lit", fw and marks_of(fw, "RevaiMapNow") >= 1)
H.check("graph: the reasons are listed below", fw and text_of(fw):find("1 -> 2  b calls a", 1, true) ~= nil)
H.check("graph: the cursor is in the box of the current step", fw and vim.api.nvim_get_current_win() == fw and vim.api.nvim_win_get_cursor(fw)[1] >= 1)
press(fw, "j")
press(fw, "<CR>")
H.check("graph Enter: closes the float and goes to step 2", floating() == nil and story.status():find("^2 of 3") ~= nil and vim.api.nvim_buf_get_name(0):find("src/b.c", 1, true) ~= nil, { story.status(), vim.api.nvim_buf_get_name(0) })
vim.fn.maparg("<leader>vM", "n", false, true).callback()
press(floating(), "q")
H.check("graph q: closes the float", floating() == nil)
vim.cmd("RevaiStory graph")
H.check("command: :RevaiStory graph opens it", floating() ~= nil)
press(floating(), "<Esc>")
vim.cmd("RevaiStory map")
H.check("command: :RevaiStory map toggles the panel", side() == nil)
vim.cmd("RevaiStory map")
H.check("command: :RevaiStory map again", side() ~= nil)
H.check("command: completes map and graph", vim.tbl_contains(vim.fn.getcompletion("RevaiStory ma", "cmdline"), "map") and vim.tbl_contains(vim.fn.getcompletion("RevaiStory gr", "cmdline"), "graph"))
reset()

-- the tree in a float, and t to switch
open_code()
story.start("m1")
vim.fn.maparg("<leader>vt", "n", false, true).callback()
fw = floating()
H.check("tree float: <leader>vt opens the tree in a float", fw ~= nil and text_of(fw):find("▶ 1  ", 1, true) ~= nil and text_of(fw):find("┌", 1, true) == nil, fw and text_of(fw))
H.check("tree float: the footer says tree", fw and vim.api.nvim_win_get_config(fw).footer[1][1]:find("tree", 1, true) ~= nil)
H.check("tree float: the current step is lit", fw and marks_of(fw, "RevaiMapNow") >= 1)
press(fw, "t")
H.check("t in the tree float: switches to the graph", floating() ~= nil and text_of(floating()):find("┌", 1, true) ~= nil and vim.api.nvim_win_get_config(floating()).footer[1][1]:find("graph", 1, true) ~= nil, text_of(floating()))
press(floating(), "t")
H.check("t again: back to the tree", text_of(floating()):find("┌", 1, true) == nil and text_of(floating()):find("▶ 1  ", 1, true) ~= nil)
press(floating(), "j")
press(floating(), "t")
press(floating(), "t")
press(floating(), "q")
H.check("tree float: q closes it", floating() == nil)
vim.cmd("RevaiStory tree")
H.check("command: :RevaiStory tree opens the tree float", floating() ~= nil and text_of(floating()):find("┌", 1, true) == nil)
H.check("command: completes tree", vim.tbl_contains(vim.fn.getcompletion("RevaiStory tr", "cmdline"), "tree"))
press(floating(), "<CR>")
H.check("tree float Enter: goes to the step under the cursor and closes", floating() == nil and story.status():find("^1 of 3") ~= nil)
reset()
vim.o.columns, vim.o.lines = 30, 20
open_code()
story.start("m1")
panel.graph("tree")
press(floating(), "t")
H.check("t when the graph does not fit: stays on the tree and says so", said("does not fit") and text_of(floating()):find("┌", 1, true) == nil, msgs)
reset()
vim.o.columns, vim.o.lines = 120, 40

-- a story with no links: a chain, and the float says so
open_code()
story.start("m2")
t = text_of(side())
H.check("no links key: the panel shows a chain in story order, each step under the one before", t:find("├─", 1, true) or t:find("└─", 1, true), t)
panel.graph()
H.check("no links key: the float title says story order", floating() ~= nil and vim.api.nvim_win_get_config(floating()).title[1][1]:find("story order", 1, true) ~= nil)
reset()

-- too small for the graph: the float falls back to the tree
vim.o.columns, vim.o.lines = 30, 20
open_code()
story.start("m1")
panel.graph()
fw = floating()
H.check("graph in a small window: the tree is shown instead", fw ~= nil and text_of(fw):find("┌", 1, true) == nil and text_of(fw):find("▶ 1", 1, true) ~= nil, fw and text_of(fw))
reset()
vim.o.columns, vim.o.lines = 120, 40

-- map data
open_code()
story.start("m1")
story.mark()
local md = story.map_data()
H.check("map_data: marks, links and the current step", md.index == 2 and H.same(md.marks, { "done", "now", "later" }) and #md.links == 2 and md.from_agent == true and md.steps[1].text == "helper adds x" and md.steps[2].text == "uses the helper", md)
reset()
H.check("map_data: nil with no walk", story.map_data() == nil)

-- the keys and the colours
H.check("keys: <leader>vm and <leader>vM are mapped", vim.fn.maparg("<leader>vm", "n") ~= "" and vim.fn.maparg("<leader>vM", "n") ~= "" and vim.fn.maparg("<leader>vt", "n") ~= "")
H.check("colours: the map groups are defined", vim.api.nvim_get_hl(0, { name = "RevaiMapNow" }).bold == true and vim.api.nvim_get_hl(0, { name = "RevaiMapDone" }).fg ~= nil and vim.api.nvim_get_hl(0, { name = "RevaiMapLink" }).fg ~= nil and vim.api.nvim_get_hl(0, { name = "RevaiMapLinkNow" }).fg ~= nil)

-- ---- the walk remembers where you were and what you reviewed, between sessions
local state_file = root .. "/.revai/review/story-m1.json"
local function reset_state(json)
  vim.fn.mkdir(vim.fs.dirname(state_file), "p")
  os.remove(state_file)
  if json then
    vim.fn.writefile({ json }, state_file)
  end
end
local function saved()
  return vim.json.decode(table.concat(vim.fn.readfile(state_file), ""))
end
local function fresh_start()
  story.stop()
  open_code()
  msgs = {}
  story.start("m1")
end

reset_state(nil)
fresh_start()
H.check("resume: with nothing saved the walk starts at step 1, and says nothing", story.status() == "1 of 3" and not said("continuing"), { story.status(), msgs })
story.next()
story.next()
H.check("resume: every move saves the position", saved().at == 3, saved())
fresh_start()
H.check("resume: a new start continues at the step you left", story.status() == "3 of 3" and said("continuing at step 3 of 3"), { story.status(), msgs })
story.goto_step(2)
story.mark()
H.check("resume: marking keeps both the step and the position", saved().at == 3 and vim.tbl_contains(saved().reviewed, 2), saved())
fresh_start()
H.check("resume: after a mark, a new start is at the next step and the mark is there", story.status() == "3 of 3" and side() ~= nil and text_of(side()):find("✓ 2  ", 1, true) ~= nil, { story.status(), side() and text_of(side()) })

reset_state('{"reviewed":[1,2]}')
fresh_start()
H.check("resume: only reviewed steps saved (an older file): start at the first one not reviewed", story.status() == "3 of 3", story.status())
reset_state('{"reviewed":[1,2,3]}')
fresh_start()
H.check("resume: everything reviewed: start at step 1", story.status() == "1 of 3 ✓", story.status())
reset_state('{"reviewed":[1],"at":99}')
fresh_start()
H.check("resume: a saved position past the end is ignored", story.status() == "2 of 3", story.status())

reset_state('{"reviewed":[1],"at":1}')
fresh_start()
local rp = side()
H.check("a current step that is reviewed shows the arrow and the check in the panel", rp ~= nil and text_of(rp):find("▶✓ 1  ", 1, true) ~= nil, rp and text_of(rp))
H.check("it is lit as the current step", rp and marks_of(rp, "RevaiMapNow") >= 1 and marks_of(rp, "RevaiMapDone") == 0)
H.check("map_data: the mark is now_done", H.same(story.map_data().marks, { "now_done", "later", "later" }), story.map_data().marks)
reset()
os.remove(state_file)
