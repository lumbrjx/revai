-- A plugin manager only puts the repo root on the runtime path.
-- That alone must load the plugin, with no extra lines in the user's config.
local H = require("helper")
local root = vim.fn.getcwd()

local script = vim.fn.tempname() .. ".lua"
vim.fn.writefile({
  [[local out = {}]],
  [[for _, c in ipairs({ "Revai", "RevaiReview", "RevaiNote", "RevaiStory", "RevaiVoice" }) do]],
  [[  out[#out + 1] = c .. "=" .. vim.fn.exists(":" .. c)]],
  [[end]],
  [[local ok, err = pcall(function() require("revai").setup({ keys = false }) end)]],
  [[out[#out + 1] = ok and "setup=ok" or ("setup=" .. tostring(err))]],
  [[io.stdout:write(table.concat(out, " "))]],
}, script)

local res = vim.system({
  vim.v.progpath, "--headless", "--clean",
  "--cmd", "set rtp^=" .. vim.fn.fnameescape(root),
  "-c", "luafile " .. vim.fn.fnameescape(script),
  "-c", "qa!",
}, { text = true }):wait(20000)

H.check(
  "the repo root alone gives every command and setup()",
  res.stdout == "Revai=2 RevaiReview=2 RevaiNote=2 RevaiStory=2 RevaiVoice=2 setup=ok",
  (res.stdout or "") .. (res.stderr or "")
)
vim.fn.delete(script)
