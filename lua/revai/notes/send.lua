-- Tell Claude about the notes: type one line into its tmux window, or copy the line.
local M = {}

-- tmux session name -> window id the owner picked
local chosen = {}

--- The one line that is typed into Claude. It never contains note text.
---@param path string absolute path of review.md
---@return string
function M.line(path)
  return "Please fix the review notes in @" .. path
end

local function run(cmd, opts)
  return vim.system(cmd, vim.tbl_extend("force", { text = true }, opts or {})):wait()
end

local function clipboard(line)
  if vim.fn.executable("wl-copy") == 1 then
    local r = run({ "wl-copy" }, { stdin = line })
    if r.code == 0 then
      return { ok = true, how = "clipboard", detail = "copied the line, paste it into Claude" }
    end
  end
  return { ok = false, how = "none", detail = "no tmux window for Claude, and wl-copy did not work (is wl-clipboard installed?)" }
end

--- Claude Code puts the name of the session in the pane title, behind a glyph or a spinner.
local function clean_title(title)
  title = title:gsub("^\226\156\179%s*", "") -- the star Claude shows when idle
  title = title:gsub("^\226[\160-\163][\128-\191]%s*", "") -- a braille spinner while it works
  return vim.trim(title)
end

--- What the picker shows: the window number, its name, the session name and the folder.
---@param c { index: string, name: string, title: string, path: string }
---@return string
local function label(c)
  local folder = c.path ~= "" and vim.fn.fnamemodify(c.path, ":t") or ""
  return ("%s  %s  %s%s"):format(
    c.index,
    c.name,
    c.title ~= "" and c.title or "(no title)",
    folder ~= "" and ("  (" .. folder .. ")") or ""
  )
end

local PANE_FORMAT = "#{window_id}\t#{window_name}\t#{pane_active}\t#{window_index}\t#{pane_title}\t#{pane_current_path}"

--- The tmux windows of this session that could be Claude, and the session name.
--- One entry per window: its active pane, because that is where the keys go.
--- Never the window Neovim itself runs in. nil when tmux does not answer.
---@param opts { target?: string }
---@return table[] | nil, string | nil
local function windows(opts)
  local target = (opts.target or "claude"):lower()
  local list = run({ "tmux", "list-panes", "-s", "-F", PANE_FORMAT })
  if list.code ~= 0 then
    return nil
  end
  local own
  if vim.env.TMUX_PANE and vim.env.TMUX_PANE ~= "" then
    local r = run({ "tmux", "display", "-p", "-t", vim.env.TMUX_PANE, "#{window_id}" })
    if r.code == 0 then
      own = vim.trim(r.stdout or "")
    end
  end
  local found = {}
  for l in (list.stdout or ""):gmatch("[^\n]+") do
    local f = vim.split(l, "\t", { plain = true })
    if f[1] and f[2] and f[3] == "1" and f[1] ~= own and f[2]:lower():find(target, 1, true) then
      found[#found + 1] = { id = f[1], name = f[2], index = f[4] or "", title = clean_title(f[5] or ""), path = f[6] or "" }
    end
  end
  local session = vim.trim(run({ "tmux", "display", "-p", "#S" }).stdout or "")
  return found, session
end

local function describe(c)
  return ("window %s %s, %s"):format(c.index, c.name, c.title ~= "" and c.title or "no title")
end

local function send_to(window, line, opts)
  local typed = run({ "tmux", "send-keys", "-t", window.id, "-l", "--", line })
  if typed.code ~= 0 then
    return { ok = false, how = "none", detail = "tmux could not type into " .. describe(window) }
  end
  if opts.submit ~= false then
    local enter = run({ "tmux", "send-keys", "-t", window.id, "Enter" })
    if enter.code ~= 0 then
      return { ok = false, how = "none", detail = "tmux could not press Enter in " .. describe(window) }
    end
  end
  return { ok = true, how = "tmux", detail = "tmux " .. describe(window) }
end

--- Ask which window, and remember the answer for this tmux session.
local function choose(candidates, session, cb)
  vim.ui.select(candidates, {
    prompt = "Send the notes to which Claude?",
    format_item = label,
  }, function(choice)
    if choice then
      chosen[session] = choice.id
    end
    cb(choice)
  end)
end

--- Forget the window the owner picked, so the next send asks again.
function M.forget()
  for k in pairs(chosen) do
    chosen[k] = nil
  end
end

--- Ask which Claude window the notes go to (always asks). `cb(window)` gets nil when there is none.
---@param opts { target?: string }
---@param cb fun(window: table | nil)
function M.pick(opts, cb)
  if not (vim.env.TMUX and vim.fn.executable("tmux") == 1) then
    return cb(nil)
  end
  local candidates, session = windows(opts or {})
  if not candidates or #candidates == 0 then
    return cb(nil)
  end
  choose(candidates, session, cb)
end

--- Send the line to Claude's tmux window, or to the clipboard when there is none.
--- One window whose name has the target in it is used. Several: the owner picks, once per session.
---@param line string
---@param opts { target?: string, submit?: boolean }
---@param cb fun(result: { ok: boolean, how: "tmux"|"clipboard"|"none", detail: string })
function M.deliver(line, opts, cb)
  opts = opts or {}
  if vim.env.TMUX and vim.fn.executable("tmux") == 1 then
    local candidates, session = windows(opts)
    if candidates then
      for _, c in ipairs(candidates) do
        if chosen[session] == c.id then
          return cb(send_to(c, line, opts))
        end
      end
      if #candidates == 1 then
        return cb(send_to(candidates[1], line, opts))
      elseif #candidates > 1 then
        return choose(candidates, session, function(choice)
          if not choice then
            return cb({ ok = false, how = "none", detail = "cancelled, nothing was sent" })
          end
          cb(send_to(choice, line, opts))
        end)
      end
    end
  end
  cb(clipboard(line))
end

return M
