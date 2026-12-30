if vim.g.loaded_revai then
  return
end
vim.g.loaded_revai = 1

vim.api.nvim_create_user_command("Revai", function(opts)
  local id, play
  for _, arg in ipairs(opts.fargs) do
    if arg == "--play" then
      play = true
    else
      id = id or arg
    end
  end
  require("revai").open(id, { play = play })
end, {
  nargs = "*",
  desc = "Open the revai viewer in a floating window (optional notes id, optional --play)",
})

local review_args = { "on", "off", "toggle", "cycle", "diff", "after", "before" }
vim.api.nvim_create_user_command("RevaiReview", function(opts)
  local arg = opts.fargs[1] or "toggle"
  local review = require("revai.review")
  if arg == "on" then
    review.enable()
  elseif arg == "off" then
    review.disable()
  elseif arg == "toggle" then
    review.toggle()
  elseif arg == "cycle" then
    review.cycle()
  elseif arg == "base" then
    review.set_base(opts.fargs[2])
  elseif arg == "scope" then
    require("revai.review.scope_ui").open()
  elseif vim.tbl_contains(review_args, arg) then
    review.set_view(arg)
  else
    vim.notify("revai review: unknown argument " .. arg, vim.log.levels.ERROR)
  end
end, {
  nargs = "*",
  complete = function(lead, cmdline)
    local words
    if cmdline:match("^%S+%s+base%s") then
      words = require("revai.review.base").names()
    else
      words = vim.list_extend({ "base", "scope" }, review_args)
    end
    return vim.tbl_filter(function(w)
      return vim.startswith(w, lead)
    end, words)
  end,
  desc = "Review mode: on, off, toggle, cycle, a view (diff, after, before), base <branch, tag or commit>, or scope (choose the folders to walk)",
})

local note_args = { "add", "remove", "list", "send", "target", "clear" }
vim.api.nvim_create_user_command("RevaiNote", function(opts)
  local arg = opts.fargs[1] or "add"
  local notes = require("revai.notes")
  if arg == "add" then
    notes.add()
  elseif arg == "remove" then
    notes.remove()
  elseif arg == "list" then
    notes.list()
  elseif arg == "send" then
    notes.send()
  elseif arg == "target" then
    notes.target()
  elseif arg == "clear" then
    notes.clear()
  else
    vim.notify("revai notes: unknown argument " .. arg, vim.log.levels.ERROR)
  end
end, {
  nargs = "?",
  complete = function()
    return note_args
  end,
  desc = "Review notes: add, remove, list, send, target (choose the Claude window), clear",
})

local story_args = { "start", "stop", "toggle", "next", "prev", "mark", "map", "graph", "tree" }
vim.api.nvim_create_user_command("RevaiStory", function(opts)
  local arg = opts.fargs[1] or "toggle"
  local story = require("revai.story")
  if arg == "start" then
    story.start(opts.fargs[2])
  elseif arg == "stop" then
    story.stop()
  elseif arg == "toggle" then
    story.toggle()
  elseif arg == "next" then
    story.next()
  elseif arg == "prev" then
    story.prev()
  elseif arg == "mark" then
    story.mark()
  elseif arg == "map" then
    require("revai.story.panel").toggle()
  elseif arg == "graph" then
    require("revai.story.panel").graph()
  elseif arg == "tree" then
    require("revai.story.panel").graph("tree")
  else
    vim.notify("revai story: unknown argument " .. arg, vim.log.levels.ERROR)
  end
end, {
  nargs = "*",
  complete = function()
    return story_args
  end,
  desc = "Story walk: start [id], stop, toggle, next, prev, mark",
})

local voice_args = { "check", "toggle" }
vim.api.nvim_create_user_command("RevaiVoice", function(opts)
  local arg = opts.fargs[1] or "toggle"
  if arg == "check" then
    vim.notify(table.concat(require("revai.voice").report(), "\n"), vim.log.levels.INFO)
  elseif arg == "toggle" then
    require("revai.notes").voice()
  else
    vim.notify("revai voice: unknown argument " .. arg, vim.log.levels.ERROR)
  end
end, {
  nargs = "?",
  complete = function()
    return voice_args
  end,
  desc = "Voice notes: check what is installed, or toggle recording",
})
