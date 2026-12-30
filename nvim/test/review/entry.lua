local H = require("helper")
vim.g.mapleader = " "
vim.cmd("runtime plugin/revai.lua")
local revai = require("revai")

local normal = { "<leader>gm", "<leader>gb", "<leader>gB", "<leader>gc", "<leader>j", "<leader>k", "<leader>vn", "<leader>vd", "<leader>vl", "<leader>vs", "<leader>vw", "<leader>vj", "<leader>vk", "<leader>vr", "<leader>vv" }
local function clear()
  for _, lhs in ipairs(normal) do
    pcall(vim.keymap.del, "n", lhs)
  end
  pcall(vim.keymap.del, "x", "<leader>vn")
end
local function mapped(mode, lhs)
  return vim.fn.maparg(lhs, mode) ~= ""
end

clear()
revai.setup({ keys = false })
local any = {}
for _, lhs in ipairs(normal) do
  if mapped("n", lhs) then
    any[#any + 1] = lhs
  end
end
H.check("keys = false creates no mapping at all", #any == 0 and not mapped("x", "<leader>vn"), any)

clear()
revai.setup()
local missing = {}
for _, lhs in ipairs(normal) do
  if not mapped("n", lhs) then
    missing[#missing + 1] = lhs
  end
end
H.check("setup maps every key", #missing == 0, missing)
H.check("the note key also works on a selection", mapped("x", "<leader>vn"))

for _, cmd in ipairs({ "RevaiReview", "RevaiNote", "RevaiStory", "RevaiVoice", "Revai" }) do
  H.check("command " .. cmd .. " exists", vim.fn.exists(":" .. cmd) == 2)
end

clear()
revai.setup({ voice = { keys = false } })
H.check("a module can switch its own keys off", not mapped("n", "<leader>vv") and mapped("n", "<leader>vn") and mapped("n", "<leader>gm"))
clear()
revai.setup({ keys = true, story = { keys = false } })
H.check("keys = true with one module off", not mapped("n", "<leader>vw") and mapped("n", "<leader>vs"))
