local H = require("helper")
vim.g.mapleader = " "
vim.cmd("runtime plugin/revai.lua")
local voice = require("revai.voice")
local box = require("revai.notes.box")
local notes = require("revai.notes")
local store = require("revai.notes.store")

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
local function key(k)
  vim.api.nvim_feedkeys(vim.keycode(k), "mx", false)
end
local function sh(dir, ...)
  local r = vim.system({ "git", "-C", dir, ... }, { text = true }):wait()
  assert(r.code == 0, r.stderr)
end

-- fake tools
local bin = vim.fn.tempname()
vim.fn.mkdir(bin, "p")
local function script(name, body)
  local lines = { "#!/bin/sh" }
  vim.list_extend(lines, vim.split(body, "\n", { plain = true }))
  vim.fn.writefile(lines, bin .. "/" .. name)
  vim.fn.setfperm(bin .. "/" .. name, "rwxr-xr-x")
  return bin .. "/" .. name
end
local pids = vim.fn.tempname()
local curl_log = vim.fn.tempname()
vim.env.FAKE_PIDS, vim.env.FAKE_CURL = pids, curl_log
local rec_ok = script(
  "rec_ok",
  [[echo $$ >> "$FAKE_PIDS"
echo data > "$1"
exec sleep 30]]
)
local trans_ok = script("trans_ok", "printf 'hello there\\n'")
local trans_fail = script("trans_fail", "echo boom >&2\nexit 1")
script("curl", [[echo "$@" >> "$FAKE_CURL"]])
local real_path = vim.env.PATH
vim.env.PATH = bin .. ":" .. real_path
local model = vim.fn.tempname()
vim.fn.writefile({ "model" }, model)
local function configure(trans, extra)
  voice.setup(vim.tbl_extend("force", { recorder = { rec_ok, "{wav}" }, transcriber = { trans, "{wav}" }, model = model, keys = false }, extra or {}))
end
local function pid_lines()
  return vim.fn.filereadable(pids) == 1 and vim.fn.readfile(pids) or {}
end
local function wait_pid(n)
  vim.wait(1000, function()
    return #pid_lines() >= n
  end, 10)
end
local function gone(pid)
  return vim.wait(1000, function()
    return vim.uv.kill(tonumber(pid), 0) ~= 0
  end, 20)
end
local function title(b)
  return vim.inspect(vim.api.nvim_win_get_config(b.win).title)
end
local function box_lines(b)
  return vim.api.nvim_buf_get_lines(b.buf, 0, -1, false)
end

-- ===== inside the box =====
configure(trans_ok)
vim.fn.delete(pids)
local b = box.open({ title = "Note", text = "a b", on_save = function() end })
vim.api.nvim_win_set_cursor(b.win, { 1, 1 })
key("<C-v>")
H.check("ctrl-v in the box starts recording", voice.recording() and vim.g.revai_voice_status == "recording")
H.check("the box title says recording", title(b):find("recording", 1, true) ~= nil, title(b))
wait_pid(1)
vim.api.nvim_win_set_cursor(b.win, { 1, 1 }) -- the cursor is where the owner left it when the text arrives
key("<C-v>")
local ok = vim.wait(3000, function()
  return box_lines(b)[1] == "ahello there b"
end, 20)
H.check("the text lands at the cursor of the box", ok, box_lines(b))
H.check("the title goes back", title(b):find("recording", 1, true) == nil, title(b))
box.close()

-- closing the box while recording drops the recording
vim.fn.delete(pids)
b = box.open({ title = "Note", text = "x", on_save = function() end })
key("<C-v>")
wait_pid(1)
local pid = pid_lines()[1]
vim.api.nvim_buf_set_lines(b.buf, 0, -1, false, { "x" })
vim.cmd("stopinsert")
key("q")
H.check("closing the box stops the recording", not voice.recording() and vim.g.revai_voice_status == nil)
H.check("the recorder process is gone", gone(pid))
H.check("nothing is inserted anywhere", box.current() == nil)

-- an error leaves the box as it was
configure(trans_fail)
vim.fn.delete(pids)
msgs = {}
b = box.open({ title = "Note", text = "keep", on_save = function() end })
key("<C-v>")
wait_pid(1)
key("<C-v>")
vim.wait(3000, function()
  return said("boom")
end, 20)
H.check("a failed transcript is reported and the box keeps its text", said("revai voice: boom") and H.same(box_lines(b), { "keep" }), { msgs, box_lines(b) })
box.close()

-- ===== notes.voice outside a box =====
configure(trans_ok)
local repo = vim.fn.tempname()
vim.fn.mkdir(repo, "p")
sh(repo, "init", "-q")
vim.fn.writefile({ "l1", "l2", "l3" }, repo .. "/a.c")
vim.cmd("edit " .. vim.fn.fnameescape(repo .. "/a.c"))
vim.api.nvim_win_set_cursor(0, { 2, 0 })
vim.fn.delete(pids)
notes.voice()
H.check("notes.voice starts recording when there is no box", voice.recording())
wait_pid(1)
notes.voice()
ok = vim.wait(3000, function()
  return box.current() ~= nil
end, 20)
H.check("the transcript opens a box on the current line with the text", ok and H.same(box_lines(box.current()), { "hello there" }) and title(box.current()):find("a.c:2", 1, true) ~= nil, ok and box_lines(box.current()))
key("<C-s>")
local list = store.open(store.root(repo)).notes
H.check("saving creates the note", #list == 1 and list[1].text == "hello there" and list[1].line == 2, list)

-- ===== :RevaiVoice =====
H.check("the command exists", vim.fn.exists(":RevaiVoice") == 2)
configure(trans_ok, { model = "/nonexistent/model.bin" })
msgs = {}
vim.cmd("RevaiVoice check")
H.check("check lists the model path and the download address", said("/nonexistent/model.bin") and said("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin"), msgs)
H.check("check never downloads", vim.fn.filereadable(curl_log) == 0)
configure("/nonexistent/whisper")
msgs = {}
vim.cmd("RevaiVoice check")
H.check("check names the missing transcriber and how to get it", said("/nonexistent/whisper") and said("whisper.cpp"), msgs)
configure(trans_ok)
msgs = {}
vim.cmd("RevaiVoice check")
H.check("check says ready when nothing is missing", said("revai voice: ready"), msgs)
msgs = {}
local okc = pcall(vim.cmd, "RevaiVoice nonsense")
H.check("a bad argument is reported", okc and said("nonsense"), msgs)
vim.env.PATH = real_path
