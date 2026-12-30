-- The small floating box where a note is written.
local M = {}

---@class RevaiBox
---@field win integer
---@field buf integer
---@field opts table

---@type RevaiBox | nil
local current

local function voice_module()
  return package.loaded["revai.voice"]
end

--- The title, with a hint while the voice is recording.
local function set_title(c)
  if not vim.api.nvim_win_is_valid(c.win) then
    return
  end
  local voice = voice_module()
  local recording = voice and voice.recording()
  local cfg = vim.api.nvim_win_get_config(c.win)
  cfg.title = " " .. c.opts.title .. (recording and " ● recording" or "") .. " "
  cfg.title_pos = "left"
  pcall(vim.api.nvim_win_set_config, c.win, cfg)
end

local function finish(c, how, text)
  if current ~= c then
    return
  end
  current = nil
  local voice = voice_module()
  if voice and voice.recording() then
    voice.cancel() -- a recording that nobody will read
  end
  if how ~= "closed" and vim.api.nvim_win_is_valid(c.win) then
    pcall(vim.api.nvim_win_close, c.win, true)
  end
  if vim.api.nvim_buf_is_valid(c.buf) then
    pcall(vim.api.nvim_buf_delete, c.buf, { force = true })
  end
  vim.cmd("stopinsert")
  if how == "save" and c.opts.on_save then
    c.opts.on_save(text)
  elseif how == "cancel" and c.opts.on_cancel then
    c.opts.on_cancel()
  end
  if c.opts.on_close then
    c.opts.on_close(how)
  end
end

--- Open the box. Only one box exists at a time: a second call focuses the first.
---@param opts { title: string, text?: string, on_save: fun(text: string), on_cancel?: fun(), on_close?: fun(how: string) }
---@return { win: integer, buf: integer }
function M.open(opts)
  if current and vim.api.nvim_win_is_valid(current.win) then
    vim.api.nvim_set_current_win(current.win)
    return { win = current.win, buf = current.buf }
  end
  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].filetype = "markdown"
  vim.bo[buf].bufhidden = "wipe"
  local lines = vim.split(opts.text or "", "\n", { plain = true })
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)

  local width = math.min(60, vim.o.columns - 4)
  local height = 8
  local win = vim.api.nvim_open_win(buf, true, {
    relative = "editor",
    width = width,
    height = height,
    row = math.max(0, math.floor((vim.o.lines - height) / 2) - 1),
    col = math.max(0, math.floor((vim.o.columns - width) / 2)),
    style = "minimal",
    border = "rounded",
    title = " " .. opts.title .. " ",
    title_pos = "left",
    footer = " Esc, then Enter: save   q: cancel ",
    footer_pos = "left",
  })
  vim.wo[win].wrap = true
  vim.wo[win].linebreak = true

  local c = { win = win, buf = buf, opts = opts }
  current = c

  local function save()
    local text = vim.trim(table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n"))
    finish(c, "save", text)
  end
  local function cancel()
    finish(c, "cancel")
  end
  -- Ctrl-s is the tmux prefix for some people, so normal mode has Enter and ZZ as well.
  vim.keymap.set({ "n", "i" }, "<C-s>", save, { buffer = buf, nowait = true, desc = "Save the note" })
  vim.keymap.set("n", "<CR>", save, { buffer = buf, nowait = true, desc = "Save the note" })
  vim.keymap.set("n", "ZZ", save, { buffer = buf, nowait = true, desc = "Save the note" })
  vim.keymap.set("n", "ZQ", cancel, { buffer = buf, nowait = true, desc = "Cancel the note" })
  vim.keymap.set({ "n", "i" }, "<C-v>", function()
    M.toggle_voice()
  end, { buffer = buf, nowait = true, desc = "Voice: record on or off" })
  vim.keymap.set("n", "q", cancel, { buffer = buf, nowait = true, desc = "Cancel the note" })
  vim.keymap.set("n", "<Esc>", cancel, { buffer = buf, nowait = true, desc = "Cancel the note" })
  vim.api.nvim_create_autocmd("WinClosed", {
    pattern = tostring(win),
    once = true,
    callback = function()
      finish(c, "closed")
    end,
  })

  vim.cmd("startinsert!")
  return { win = win, buf = buf }
end

--- Start or stop recording. The text of the speech is put at the cursor of the box.
function M.toggle_voice()
  local c = current
  if not c then
    return
  end
  require("revai.voice").toggle(function(text, err)
    if current ~= c then
      return -- the box was closed: drop the result
    end
    set_title(c)
    if text then
      M.insert(text)
    elseif err then
      vim.notify("revai voice: " .. err, vim.log.levels.WARN)
    end
  end)
  set_title(c)
end

---@return { win: integer, buf: integer } | nil
function M.current()
  if current and vim.api.nvim_win_is_valid(current.win) then
    return { win = current.win, buf = current.buf }
  end
  return nil
end

--- Close the box without saving and without cancel or save callbacks.
function M.close()
  if current then
    finish(current, "close")
  end
end

--- Put text at the cursor of the open box.
---@param text string
function M.insert(text)
  local c = current
  if not c or not vim.api.nvim_win_is_valid(c.win) then
    return
  end
  local row, col = unpack(vim.api.nvim_win_get_cursor(c.win))
  local line = vim.api.nvim_buf_get_lines(c.buf, row - 1, row, false)[1] or ""
  local before, after = line:sub(1, col), line:sub(col + 1)
  local parts = vim.split(text, "\n", { plain = true })
  local new
  local new_col
  if #parts == 1 then
    new = { before .. parts[1] .. after }
    new_col = #before + #parts[1]
  else
    new = { before .. parts[1] }
    for i = 2, #parts - 1 do
      new[#new + 1] = parts[i]
    end
    new[#new + 1] = parts[#parts] .. after
    new_col = #parts[#parts]
  end
  vim.api.nvim_buf_set_lines(c.buf, row - 1, row, false, new)
  vim.api.nvim_win_set_cursor(c.win, { row + #parts - 1, new_col })
end

return M
