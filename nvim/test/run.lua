-- Run with: nvim --headless -u NONE --cmd "set rtp+=." -l nvim/test/run.lua
local failed = 0

local function check(name, ok, detail)
  if ok then
    print("ok   " .. name)
  else
    failed = failed + 1
    print("FAIL " .. name .. (detail and (": " .. tostring(detail)) or ""))
  end
end

local function same(a, b)
  return vim.inspect(a) == vim.inspect(b)
end

vim.opt.rtp:append(vim.fn.getcwd())
local revai = require("revai")

check("cmd without id", same(revai.cmd(nil), { "revai" }), vim.inspect(revai.cmd(nil)))
check("cmd with id", same(revai.cmd("a3f9"), { "revai", "a3f9" }), vim.inspect(revai.cmd("a3f9")))
check("cmd with id and play", same(revai.cmd("a3f9", true), { "revai", "a3f9", "--play" }), vim.inspect(revai.cmd("a3f9", true)))
check("cmd with play only", same(revai.cmd(nil, true), { "revai", "--play" }), vim.inspect(revai.cmd(nil, true)))

local d = revai.dims(200, 50)
check("dims big", d.width == 180 and d.height == 45 and d.row == 2 and d.col == 10, vim.inspect(d))
local s = revai.dims(40, 10)
check("dims small", s.width >= 20 and s.height >= 6, vim.inspect(s))

-- Capture notifications.
local notes = {}
local real_notify = vim.notify
vim.notify = function(msg, level)
  table.insert(notes, { msg = msg, level = level })
end

-- No `revai` on the PATH: an error, and no window.
local real_path = vim.env.PATH
vim.env.PATH = "/nonexistent"
local before = #vim.api.nvim_list_wins()
revai.open("a3f9")
check("missing binary opens no window", #vim.api.nvim_list_wins() == before)
check(
  "missing binary says so",
  #notes == 1 and notes[1].level == vim.log.levels.ERROR and notes[1].msg:find("revai", 1, true) ~= nil,
  vim.inspect(notes)
)

-- A bad id never reaches the shell or the window.
vim.env.PATH = real_path
notes = {}
revai.open("../x; rm -rf /")
check("bad id opens no window", #vim.api.nvim_list_wins() == before)
check("bad id is reported", #notes == 1 and notes[1].level == vim.log.levels.ERROR, vim.inspect(notes))

-- A fake `revai` that stays alive: a rounded floating window opens.
local dir = vim.fn.tempname()
vim.fn.mkdir(dir, "p")
local fake = dir .. "/revai"
vim.fn.writefile({ "#!/bin/sh", "sleep 5" }, fake)
vim.fn.setfperm(fake, "rwxr-xr-x")
vim.env.PATH = dir .. ":" .. real_path
notes = {}
revai.open("a3f9")
local wins = vim.api.nvim_list_wins()
check("window opens", #wins == before + 1 and #notes == 0, vim.inspect(notes))
local cfg = vim.api.nvim_win_get_config(wins[#wins])
check("window is floating and rounded", cfg.relative == "editor" and type(cfg.border) == "table", vim.inspect(cfg.border))
vim.cmd("silent! bwipeout!")

-- The command exists after the plugin file is sourced.
vim.cmd("source plugin/revai.lua")
check(":Revai exists", vim.fn.exists(":Revai") == 2)

-- :Revai a3f9 --play hands both to the viewer.
local argsfile = dir .. "/args"
vim.fn.writefile({ "#!/bin/sh", 'echo "$@" > ' .. argsfile, "sleep 5" }, fake)
vim.cmd("Revai a3f9 --play")
vim.wait(2000, function()
  return vim.fn.filereadable(argsfile) == 1 and #vim.fn.readfile(argsfile) > 0
end)
local got = vim.fn.filereadable(argsfile) == 1 and vim.fn.readfile(argsfile)[1] or nil
check(":Revai a3f9 --play passes --play on", got == "a3f9 --play", got)
vim.cmd("silent! bwipeout!")

-- Health check runs.
local ok, err = pcall(require("revai.health").check)
check("health.check runs", ok, err)

vim.notify = real_notify
if failed > 0 then
  print(failed .. " check(s) failed")
  os.exit(1)
end
print("all checks passed")
