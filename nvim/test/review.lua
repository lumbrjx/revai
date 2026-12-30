-- Run all review mode tests, or one module:
--   nvim --headless -u NONE --cmd "set rtp+=." -l nvim/test/review.lua [module]
local cwd = vim.fn.getcwd()
vim.opt.rtp:append(cwd)
package.path = cwd .. "/nvim/test/?.lua;" .. package.path
local H = require("helper")
local only = arg and arg[1]
local files = vim.fn.glob(cwd .. "/nvim/test/review/*.lua", false, true)
table.sort(files)
for _, f in ipairs(files) do
  local name = vim.fn.fnamemodify(f, ":t:r")
  if not only or only == name then
    print("== " .. name)
    local ok, err = pcall(dofile, f)
    if not ok then
      H.check(name .. " loads", false, err)
    end
  end
end
H.finish()
