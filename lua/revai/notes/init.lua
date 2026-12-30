-- Notes to Claude: write a note on a line, see a sign, send all notes in one message.
local box = require("revai.notes.box")
local signs = require("revai.notes.signs")
local store = require("revai.notes.store")

local M = {}

M.opts = { sign = "✎", target = "claude", submit = true }

local stores = {} -- real root -> store

--- The store of the repo a buffer belongs to. nil for non file buffers and files outside a repo.
---@param buf? integer
---@return RevaiStore | nil
function M.store(buf)
  buf = buf or vim.api.nvim_get_current_buf()
  if not vim.api.nvim_buf_is_valid(buf) or vim.bo[buf].buftype ~= "" then
    return nil
  end
  local name = vim.api.nvim_buf_get_name(buf)
  if name == "" then
    return nil
  end
  local root = store.root(name)
  if not root then
    return nil
  end
  local key = vim.uv.fs_realpath(root) or root
  if not stores[key] then
    stores[key] = store.open(root)
  end
  return stores[key]
end

--- Show the signs again in every loaded buffer of the store's repo.
---@param s RevaiStore
function M.refresh(s)
  for _, b in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_loaded(b) and vim.bo[b].buftype == "" and signs.relative(b, s) then
      signs.attach(b, s)
    end
  end
end

local function warn(msg)
  vim.notify("revai notes: " .. msg, vim.log.levels.WARN)
end

--- The store and file of the current buffer, with the signs up to date. Warns and returns nil if there are none.
local function context()
  local buf = vim.api.nvim_get_current_buf()
  local s = M.store(buf)
  local file = s and signs.relative(buf, s)
  if not file then
    warn("not in a git repo")
    return nil
  end
  store.reload(s)
  if signs.attached(buf) then
    signs.sync(buf, s)
  else
    signs.attach(buf, s)
  end
  return buf, s, file
end

--- Write a note for the cursor line (or the given lines). A note on that line is edited.
---@param opts? { text?: string, line?: integer, end_line?: integer }
function M.add(opts)
  opts = opts or {}
  local buf, s, file = context()
  if not buf then
    return
  end
  local l1 = opts.line or vim.fn.line(".")
  local l2 = opts.end_line or l1
  local existing = signs.at(buf, l1)
  box.open({
    title = ("Note for %s:%d"):format(file, l1),
    text = opts.text or (existing and existing.text) or "",
    on_save = function(text)
      if text == "" then
        if existing then
          store.remove(s, existing.id)
          M.refresh(s)
        end
        return
      end
      if existing then
        store.update(s, existing.id, text)
      else
        local code = vim.api.nvim_buf_get_lines(buf, l1 - 1, l2, false)
        store.add(s, { file = file, line = l1, end_line = l2, code = code, text = text })
      end
      M.refresh(s)
    end,
  })
end

--- Remove the note on the cursor line.
function M.remove()
  local buf, s = context()
  if not buf then
    return
  end
  local n = signs.at(buf, vim.fn.line("."))
  if not n then
    warn("no note on this line")
    return
  end
  store.remove(s, n.id)
  M.refresh(s)
end

local function sorted(s)
  local out = vim.deepcopy(s.notes)
  table.sort(out, function(a, b)
    if a.file ~= b.file then
      return a.file < b.file
    end
    return a.line < b.line
  end)
  return out
end

local function entry_line(n)
  local first = vim.split(n.text, "\n", { plain = true })[1]
  return ("%s%s:%d  %s"):format(n.sent_at and "✓ " or "  ", n.file, n.line, first)
end

--- A floating list of all notes. Enter jumps, d deletes, q closes.
function M.list()
  local s = M.store()
  if not s then
    warn("not in a git repo")
    return
  end
  store.reload(s)
  if #s.notes == 0 then
    warn("no notes yet")
    return
  end
  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].bufhidden = "wipe"
  local items
  local function render()
    items = sorted(s)
    local lines = {}
    for i, n in ipairs(items) do
      lines[i] = entry_line(n)
    end
    vim.bo[buf].modifiable = true
    vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
    vim.bo[buf].modifiable = false
    return lines
  end
  local lines = render()
  local longest = 30
  for _, l in ipairs(lines) do
    longest = math.max(longest, vim.fn.strdisplaywidth(l) + 2)
  end
  local win = vim.api.nvim_open_win(buf, true, {
    relative = "editor",
    width = math.min(longest, vim.o.columns - 6),
    height = math.min(#lines, 15),
    row = math.max(0, math.floor((vim.o.lines - math.min(#lines, 15)) / 2) - 1),
    col = math.max(0, math.floor((vim.o.columns - math.min(longest, vim.o.columns - 6)) / 2)),
    style = "minimal",
    border = "rounded",
    title = " Notes ",
    title_pos = "left",
  })
  local function close()
    if vim.api.nvim_win_is_valid(win) then
      vim.api.nvim_win_close(win, true)
    end
  end
  local function selected()
    return items[vim.api.nvim_win_get_cursor(win)[1]]
  end
  vim.keymap.set("n", "q", close, { buffer = buf, nowait = true })
  vim.keymap.set("n", "<Esc>", close, { buffer = buf, nowait = true })
  vim.keymap.set("n", "<CR>", function()
    local n = selected()
    close()
    if not n then
      return
    end
    vim.cmd("edit " .. vim.fn.fnameescape(s.root .. "/" .. n.file))
    vim.api.nvim_win_set_cursor(0, { math.min(n.line, vim.api.nvim_buf_line_count(0)), 0 })
    vim.cmd("normal! zz")
  end, { buffer = buf, nowait = true })
  vim.keymap.set("n", "d", function()
    local n = selected()
    if not n then
      return
    end
    store.remove(s, n.id)
    M.refresh(s)
    if #s.notes == 0 then
      close()
      return
    end
    local row = math.min(vim.api.nvim_win_get_cursor(win)[1], #s.notes)
    render()
    vim.api.nvim_win_set_cursor(win, { row, 0 })
  end, { buffer = buf, nowait = true })
end

--- Write all unsent notes to `.revai/review.md` and tell Claude about it in one line.
function M.send()
  local buf = vim.api.nvim_get_current_buf()
  local s = M.store(buf)
  if not s then
    warn("not in a git repo")
    return
  end
  if signs.attached(buf) then
    signs.sync(buf, s)
  end
  store.reload(s)
  local pending = store.pending(s)
  if #pending == 0 then
    vim.notify("revai notes: no notes to send", vim.log.levels.INFO)
    return
  end
  local path = require("revai.notes.export").write(s.root, pending)
  local line = require("revai.notes.send").line(path)
  require("revai.notes.send").deliver(line, { target = M.opts.target, submit = M.opts.submit }, function(res)
    if not res.ok then
      warn(res.detail)
      return
    end
    local ids = {}
    for _, n in ipairs(pending) do
      ids[#ids + 1] = n.id
    end
    store.mark_sent(s, ids)
    M.refresh(s)
    vim.notify(("revai notes: sent %d note%s (%s)"):format(#pending, #pending == 1 and "" or "s", res.detail), vim.log.levels.INFO)
  end)
end

--- Record with the voice. In a note box the text goes into the box. Elsewhere it opens a new note box.
function M.voice()
  if box.current() then
    box.toggle_voice()
    return
  end
  local buf, line = vim.api.nvim_get_current_buf(), vim.fn.line(".")
  require("revai.voice").toggle(function(text, err)
    if text then
      M.add({ text = text, line = vim.api.nvim_get_current_buf() == buf and line or nil })
    elseif err then
      warn("voice: " .. err)
    end
  end)
end

--- Choose which Claude window the notes go to. The choice is kept until Neovim closes.
function M.target()
  local send = require("revai.notes.send")
  send.forget()
  send.pick({ target = M.opts.target }, function(window)
    if window then
      vim.notify(
        ("revai notes: notes will go to window %s %s, %s"):format(window.index, window.name, window.title ~= "" and window.title or "no title"),
        vim.log.levels.INFO
      )
    else
      warn("no tmux window with " .. M.opts.target .. " in its name")
    end
  end)
end

--- Remove the notes that were already sent.
function M.clear()
  local s = M.store()
  if not s then
    warn("not in a git repo")
    return
  end
  store.clear_sent(s)
  M.refresh(s)
end

---@param opts? { keys?: boolean, sign?: string, target?: string, submit?: boolean }
function M.setup(opts)
  opts = opts or {}
  for _, k in ipairs({ "sign", "target", "submit" }) do
    if opts[k] ~= nil then
      M.opts[k] = opts[k]
    end
  end
  signs.text = M.opts.sign

  local group = vim.api.nvim_create_augroup("RevaiNotes", { clear = true })
  vim.api.nvim_create_autocmd("BufWinEnter", {
    group = group,
    callback = function(a)
      local s = M.store(a.buf)
      if s and #s.notes > 0 and signs.relative(a.buf, s) then
        signs.attach(a.buf, s)
      end
    end,
  })
  vim.api.nvim_create_autocmd({ "BufWritePost", "BufLeave" }, {
    group = group,
    callback = function(a)
      if signs.attached(a.buf) then
        local s = M.store(a.buf)
        if s then
          signs.sync(a.buf, s)
        end
      end
    end,
  })

  if opts.keys ~= false then
    vim.keymap.set("n", "<leader>vn", M.add, { desc = "Note: add or edit on this line" })
    vim.keymap.set("x", "<leader>vn", function()
      local a, b = vim.fn.line("v"), vim.fn.line(".")
      if a > b then
        a, b = b, a
      end
      vim.cmd("normal! \27")
      M.add({ line = a, end_line = b })
    end, { desc = "Note: add or edit on the selected lines" })
    vim.keymap.set("n", "<leader>vd", M.remove, { desc = "Note: delete on this line" })
    vim.keymap.set("n", "<leader>vl", M.list, { desc = "Note: list all" })
    vim.keymap.set("n", "<leader>vs", function()
      M.send()
    end, { desc = "Note: send all to Claude" })
  end
end

return M
