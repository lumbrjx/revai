local M = {}

--- The command that runs the viewer. Always a list, never a shell string.
---@param id string|nil
---@param play boolean|nil start playing the story from step 1
---@return string[]
function M.cmd(id, play)
  local cmd = { "revai" }
  if id and id ~= "" then
    cmd[#cmd + 1] = id
  end
  if play then
    cmd[#cmd + 1] = "--play"
  end
  return cmd
end

--- Size and place of the floating window: about 90% of the screen, centered.
---@param cols integer
---@param lines integer
---@return { width: integer, height: integer, row: integer, col: integer }
function M.dims(cols, lines)
  local width = math.min(cols, math.max(20, math.floor(cols * 0.9)))
  local height = math.min(lines, math.max(6, math.floor(lines * 0.9)))
  return {
    width = width,
    height = height,
    row = math.max(0, math.floor((lines - height) / 2)),
    col = math.max(0, math.floor((cols - width) / 2)),
  }
end

local function start_terminal(cmd, on_exit)
  if vim.fn.has("nvim-0.11") == 1 then
    return vim.fn.jobstart(cmd, { term = true, on_exit = on_exit })
  end
  return vim.fn.termopen(cmd, { on_exit = on_exit })
end

--- Open the viewer in a floating terminal.
---@param id string|nil
---@param opts { play: boolean|nil }|nil
function M.open(id, opts)
  if vim.fn.executable("revai") ~= 1 then
    vim.notify(
      "revai: the `revai` program was not found on your PATH. Install it with `cargo install --path .`",
      vim.log.levels.ERROR
    )
    return
  end
  if id and id ~= "" and not id:match("^[a-z0-9]+$") then
    vim.notify("revai: a notes id is made of a-z and 0-9 only", vim.log.levels.ERROR)
    return
  end

  local d = M.dims(vim.o.columns, vim.o.lines - vim.o.cmdheight)
  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].bufhidden = "wipe"
  local win = vim.api.nvim_open_win(buf, true, {
    relative = "editor",
    width = d.width,
    height = d.height,
    row = d.row,
    col = d.col,
    style = "minimal",
    border = "rounded",
  })
  start_terminal(M.cmd(id, opts and opts.play), function(_, code)
    vim.schedule(function()
      if code ~= 0 then
        -- Keep the window open so the error message can be read.
        vim.notify("revai exited with an error. Press q to close this window.", vim.log.levels.WARN)
        if vim.api.nvim_buf_is_valid(buf) then
          vim.keymap.set("n", "q", function()
            if vim.api.nvim_win_is_valid(win) then
              vim.api.nvim_win_close(win, true)
            end
          end, { buffer = buf, nowait = true })
        end
        return
      end
      if vim.api.nvim_win_is_valid(win) then
        vim.api.nvim_win_close(win, true)
      end
    end)
  end)
  vim.cmd("startinsert")
end

--- Set up the whole plugin: review mode, notes, story walk and voice.
--- `keys = false` creates no mappings. Each part also takes its own options table.
---@param opts? { keys?: boolean, review?: table, notes?: table, story?: table, voice?: table }
function M.setup(opts)
  opts = opts or {}
  local function part(name)
    local t = vim.deepcopy(opts[name] or {})
    if opts.keys == false then
      t.keys = false
    end
    return t
  end
  require("revai.review").setup(part("review"))
  require("revai.notes").setup(part("notes"))
  require("revai.story").setup(part("story"))
  require("revai.voice").setup(part("voice"))
end

return M
