-- Voice: record with a key, turn the speech into text offline.
-- The tools are settings (command lists). This code never installs or downloads anything.
local M = {}

local state = {
  opts = {},
  rec = nil, -- { handle, dir, wav, transcribe }
  busy = false, -- transcribing
}

local function default_recorder()
  if vim.fn.executable("pw-record") == 0 and vim.fn.executable("arecord") == 1 then
    return { "arecord", "-q", "-f", "S16_LE", "-r", "16000", "-c", "1", "{wav}" }
  end
  return { "pw-record", "--rate", "16000", "--channels", "1", "{wav}" }
end

local function resolved()
  local o = state.opts
  return {
    recorder = o.recorder or default_recorder(),
    transcriber = o.transcriber or { "whisper-cli", "-m", "{model}", "-f", "{wav}", "-nt", "-np", "-l", "{lang}" },
    model = vim.fn.expand(o.model or "~/.local/share/revai/ggml-base.en.bin"),
    language = o.language or "en",
  }
end

--- Replace `{wav}`, `{model}` and `{lang}` inside every argument.
local function subst(cmd, vars)
  local out = {}
  for i, arg in ipairs(cmd) do
    out[i] = (arg:gsub("{(%a+)}", function(k)
      return vars[k]
    end))
  end
  return out
end

--- What is missing: the recorder, the transcriber, the model file.
---@return { ok: boolean, missing: string[] }
function M.check()
  local o = resolved()
  local missing = {}
  if vim.fn.executable(o.recorder[1]) == 0 then
    missing[#missing + 1] = o.recorder[1]
  end
  if vim.fn.executable(o.transcriber[1]) == 0 then
    missing[#missing + 1] = o.transcriber[1]
  end
  if vim.fn.filereadable(o.model) == 0 then
    missing[#missing + 1] = o.model
  end
  return { ok = #missing == 0, missing = missing }
end

local MODEL_URL = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin"

--- Lines that say what is missing and where to get it. Nothing is downloaded.
---@return string[]
function M.report()
  local c = M.check()
  if c.ok then
    return { "revai voice: ready" }
  end
  local o = resolved()
  local lines = {}
  for _, item in ipairs(c.missing) do
    if item == o.recorder[1] then
      lines[#lines + 1] = ("revai voice: recorder not found: %s (install pipewire-utils for pw-record, or alsa-utils for arecord)"):format(item)
    elseif item == o.transcriber[1] then
      lines[#lines + 1] = ("revai voice: transcriber not found: %s (install whisper.cpp, it provides whisper-cli)"):format(item)
    else
      lines[#lines + 1] = ("revai voice: model file not found: %s (download %s to that path)"):format(item, MODEL_URL)
    end
  end
  return lines
end

---@return boolean
function M.recording()
  return state.rec ~= nil
end

local function warn(msg)
  vim.notify("revai voice: " .. msg, vim.log.levels.WARN)
end

---@return boolean
function M.start()
  if state.rec then
    warn("already recording")
    return false
  end
  if state.busy then
    warn("still turning the last recording into text")
    return false
  end
  local c = M.check()
  if not c.ok then
    warn("missing: " .. table.concat(c.missing, ", "))
    return false
  end
  local o = resolved()
  local dir = vim.fn.tempname()
  vim.fn.mkdir(dir, "p", 448) -- 0700: only the owner
  local wav = dir .. "/rec.wav"
  local vars = { wav = wav, model = o.model, lang = o.language }
  local ok, handle = pcall(vim.system, subst(o.recorder, vars), { stdout = false, stderr = false })
  if not ok then
    vim.fn.delete(dir, "rf")
    warn("could not start the recorder: " .. tostring(handle))
    return false
  end
  state.rec = { handle = handle, dir = dir, wav = wav, transcribe = subst(o.transcriber, vars) }
  vim.g.revai_voice_status = "recording"
  vim.notify("revai voice: recording, press the key again to stop", vim.log.levels.INFO)
  return true
end

--- Keep the words of the transcript: drop empty lines and lines that are only a marker like [BLANK_AUDIO].
local function clean(out)
  local parts = {}
  for line in (out or ""):gmatch("[^\r\n]+") do
    local t = vim.trim(line)
    if t ~= "" and not t:match("^%[[^%]]*%]$") then
      parts[#parts + 1] = t
    end
  end
  return table.concat(parts, " ")
end

--- Stop recording and turn the speech into text. `cb(text)` or `cb(nil, error)`, on the main loop.
---@param cb fun(text: string | nil, err: string | nil)
function M.stop(cb)
  local rec = state.rec
  if not rec then
    vim.schedule(function()
      cb(nil, "not recording")
    end)
    return
  end
  state.rec = nil
  state.busy = true
  vim.g.revai_voice_status = "transcribing"
  pcall(function()
    rec.handle:kill(2) -- SIGINT, so the recorder finishes the wav file
  end)
  rec.handle:wait(1500)

  local function finish(text, err)
    vim.fn.delete(rec.dir, "rf")
    state.busy = false
    vim.g.revai_voice_status = nil
    cb(text, err)
  end

  local stat = vim.uv.fs_stat(rec.wav)
  if not stat or stat.size == 0 then
    vim.schedule(function()
      finish(nil, "no audio")
    end)
    return
  end
  vim.system(rec.transcribe, { text = true }, function(r)
    vim.schedule(function()
      if r.code ~= 0 then
        local first = vim.split(r.stderr or "", "\n", { plain = true })[1]
        return finish(nil, (first and first ~= "") and first or "transcriber failed")
      end
      local text = clean(r.stdout)
      if text == "" then
        return finish(nil, "heard nothing")
      end
      finish(text)
    end)
  end)
end

function M.toggle(cb)
  if state.rec then
    M.stop(cb)
  else
    M.start()
  end
end

--- Stop recording and drop everything: no text, no callback.
function M.cancel()
  local rec = state.rec
  if not rec then
    return
  end
  state.rec = nil
  pcall(function()
    rec.handle:kill(2)
  end)
  rec.handle:wait(1500)
  vim.fn.delete(rec.dir, "rf")
  vim.g.revai_voice_status = nil
end

---@param opts? { recorder?: string[], transcriber?: string[], model?: string, language?: string, keys?: boolean }
function M.setup(opts)
  opts = opts or {}
  state.opts = opts
  local group = vim.api.nvim_create_augroup("RevaiVoice", { clear = true })
  vim.api.nvim_create_autocmd("VimLeavePre", { group = group, callback = M.cancel })
  if opts.keys ~= false then
    vim.keymap.set("n", "<leader>vv", function()
      require("revai.notes").voice()
    end, { desc = "Voice: record on or off" })
  end
end

return M
