local H = require("helper")
local voice = require("revai.voice")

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

-- fake tools: no microphone, no whisper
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
local args_log = vim.fn.tempname()
vim.env.FAKE_PIDS, vim.env.FAKE_ARGS = pids, args_log
local rec_ok = script(
  "rec_ok",
  [[echo $$ >> "$FAKE_PIDS"
echo data > "$1"
exec sleep 30]]
)
local rec_dies = script("rec_dies", "exit 0")
local trans_ok = script("trans_ok", "printf '  hello there  \\n'")
local trans_fail = script("trans_fail", "echo boom >&2\nexit 1")
local trans_blank = script("trans_blank", "printf '[BLANK_AUDIO]\\n'")
local trans_args = script(
  "trans_args",
  [[echo "$#" > "$FAKE_ARGS"
for a in "$@"; do printf '[%s]\n' "$a" >> "$FAKE_ARGS"; done
echo ok]]
)
local model = vim.fn.tempname()
vim.fn.writefile({ "model" }, model)

local function configure(rec, trans, extra)
  voice.setup(vim.tbl_extend("force", { recorder = { rec, "{wav}" }, transcriber = trans, model = model, language = "en", keys = false }, extra or {}))
end
local function pid_lines()
  return vim.fn.filereadable(pids) == 1 and vim.fn.readfile(pids) or {}
end
local function alive(pid)
  return pid ~= nil and vim.uv.kill(tonumber(pid), 0) == 0
end
-- The fake recorder writes its pid a moment after it starts.
local function start_wait()
  local n = #pid_lines()
  local ok = voice.start()
  if ok then
    vim.wait(1000, function()
      return #pid_lines() > n
    end, 10)
  end
  return ok
end
local function gone(pid)
  return vim.wait(1000, function()
    return not alive(pid)
  end, 20)
end
local function stop_and_wait()
  local got
  voice.stop(function(text, err)
    got = { text = text, err = err }
  end)
  vim.wait(3000, function()
    return got ~= nil
  end, 20)
  return got
end

-- ===== check =====
configure(rec_ok, { trans_ok, "-f", "{wav}" })
H.check("check: everything present", voice.check().ok == true and #voice.check().missing == 0, voice.check())
configure(rec_ok, { trans_ok, "-f", "{wav}" }, { model = "/nonexistent/model.bin" })
local c = voice.check()
H.check("check: a missing model path is listed", c.ok == false and vim.tbl_contains(c.missing, "/nonexistent/model.bin"), c)
configure("/nonexistent/recorder", { "/nonexistent/whisper", "{wav}" })
c = voice.check()
H.check("check: a missing recorder and transcriber are listed", c.ok == false and #c.missing == 2, c)
msgs = {}
H.check("start with something missing: false, and the message lists it", voice.start() == false and said("/nonexistent/recorder"), msgs)

-- ===== record, stop, transcribe =====
vim.fn.delete(pids)
configure(rec_ok, { trans_ok, "-f", "{wav}" })
msgs = {}
H.check("start works", voice.start() == true and voice.recording() == true, msgs)
H.check("status is recording", vim.g.revai_voice_status == "recording")
H.check("a notification tells how to stop", said("press the key again to stop"), msgs)
vim.wait(1000, function()
  return #pid_lines() > 0
end, 10)
local pid = pid_lines()[1]
H.check("the recorder is running", pid and alive(pid), pid_lines())
local got = stop_and_wait()
H.check("stop gives the trimmed text", got and got.text == "hello there" and got.err == nil, got)
H.check("status is cleared", vim.g.revai_voice_status == nil and not voice.recording())
H.check("the recorder process is gone", gone(pid))

-- start twice
vim.fn.delete(pids)
start_wait()
msgs = {}
H.check("a second start is refused", voice.start() == false, msgs)
H.check("only one recorder process exists", #pid_lines() == 1, pid_lines())
pid = pid_lines()[1]
got = stop_and_wait()
H.check("stop after two starts still works", got and got.text == "hello there", got)
gone(pid)

-- stop when idle
got = stop_and_wait()
H.check("stop when idle", got and got.text == nil and got.err == "not recording", got)

-- failures
configure(rec_ok, { trans_fail, "{wav}" })
start_wait()
pid = pid_lines()[#pid_lines()]
got = stop_and_wait()
H.check("a failing transcriber gives its first stderr line", got and got.text == nil and got.err == "boom", got)
H.check("status is cleared after a failure", vim.g.revai_voice_status == nil)
gone(pid)

configure(rec_ok, { trans_blank, "{wav}" })
start_wait()
pid = pid_lines()[#pid_lines()]
got = stop_and_wait()
H.check("only a silence marker means heard nothing", got and got.text == nil and got.err == "heard nothing", got)
gone(pid)

configure(rec_dies, { trans_ok, "{wav}" })
voice.start()
vim.wait(200)
got = stop_and_wait()
H.check("a recorder that died without audio gives no audio", got and got.text == nil and got.err == "no audio", got)
H.check("and recording() is false after that", not voice.recording())

-- placeholders and argument boundaries
configure(rec_ok, { trans_args, "--model={model}", "{wav}", "-l", "{lang}", "a b; c" }, { language = "fr" })
start_wait()
pid = pid_lines()[#pid_lines()]
got = stop_and_wait()
local a = vim.fn.readfile(args_log)
H.check("placeholders are replaced inside an argument", a[2] == "[--model=" .. model .. "]" and a[4] == "[-l]" and a[5] == "[fr]", a)
H.check("an argument with a space and a semicolon stays one argument", a[1] == "5" and a[6] == "[a b; c]", a)
H.check("the wav placeholder points into a private folder", a[3]:match("^%[.+/rec%.wav%]$") ~= nil, a[3])
local wav_dir = (a[3]:match("^%[(.+)/rec%.wav%]$"))
H.check("the wav folder is deleted after the transcript", wav_dir and vim.fn.isdirectory(wav_dir) == 0, wav_dir)
gone(pid)

-- cancel
vim.fn.delete(pids)
configure(rec_ok, { trans_ok, "{wav}" })
start_wait()
pid = pid_lines()[1]
voice.cancel()
H.check("cancel stops the recording and clears the status", not voice.recording() and vim.g.revai_voice_status == nil)
H.check("cancel kills the recorder", gone(pid))
