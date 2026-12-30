local H = require("helper")
local colors = require("revai.review.colors")
colors.setup()

local function hl(name)
  return vim.api.nvim_get_hl(0, { name = name, link = false })
end

local function check_all(label)
  H.check(label .. ": add row", hl("ReviewAddRow").bg == 0x143622, hl("ReviewAddRow"))
  H.check(label .. ": delete row", hl("ReviewDelRow").bg == 0x421c20, hl("ReviewDelRow"))
  H.check(label .. ": change row", hl("ReviewChgRow").bg == 0x363016, hl("ReviewChgRow"))
  H.check(label .. ": add word", hl("ReviewAddWord").bg == 0x246038 and hl("ReviewAddWord").bold == true, hl("ReviewAddWord"))
  H.check(
    label .. ": delete word",
    hl("ReviewDelWord").bg == 0x762a30 and hl("ReviewDelWord").bold == true and hl("ReviewDelWord").strikethrough == true,
    hl("ReviewDelWord")
  )
  H.check(label .. ": bar", hl("ReviewBar").fg == 0x7aa2f7 and hl("ReviewBar").bold == true, hl("ReviewBar"))
  H.check(label .. ": note", hl("ReviewNote").fg == 0x6e7681 and hl("ReviewNote").italic == true, hl("ReviewNote"))
  H.check(label .. ": old number", hl("ReviewOldNr").fg == 0x565f89, hl("ReviewOldNr"))
  H.check(label .. ": note sign", hl("RevaiNoteSign").fg == 0xe0af68, hl("RevaiNoteSign"))
  H.check(label .. ": stale note sign", hl("RevaiNoteStale").fg == 0xf7768e, hl("RevaiNoteStale"))
  H.check(label .. ": sent note sign", hl("RevaiNoteSent").fg == 0x565f89, hl("RevaiNoteSent"))
  H.check(label .. ": story reason", hl("RevaiStoryWhy").fg == 0xc0caf5 and hl("RevaiStoryWhy").bg == 0x1f2335, hl("RevaiStoryWhy"))
  H.check(label .. ": story what", hl("RevaiStoryWhat").fg == 0x7a88cf and hl("RevaiStoryWhat").bg == 0x1f2335, hl("RevaiStoryWhat"))
  H.check(label .. ": story bar", hl("RevaiStoryBar").fg == 0xe0af68 and hl("RevaiStoryBar").bold == true, hl("RevaiStoryBar"))
end

check_all("after setup")
colors.setup() -- idempotent
vim.cmd("colorscheme default")
check_all("after colorscheme")
