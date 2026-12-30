-- Highlight groups of the review mode. Same colours as the revai viewer.
local M = {}

local groups = {
  ReviewAddRow = { bg = "#143622" },
  ReviewDelRow = { bg = "#421c20" },
  ReviewChgRow = { bg = "#363016" },
  ReviewAddWord = { bg = "#246038", bold = true },
  ReviewDelWord = { bg = "#762a30", bold = true, strikethrough = true },
  ReviewBar = { fg = "#7aa2f7", bold = true },
  ReviewNote = { fg = "#6e7681", italic = true },
  ReviewOldNr = { fg = "#565f89" },
  RevaiNoteSign = { fg = "#e0af68" },
  RevaiNoteStale = { fg = "#f7768e" },
  RevaiNoteSent = { fg = "#565f89" },
  RevaiStoryWhy = { fg = "#c0caf5", bg = "#1f2335" },
  RevaiStoryWhat = { fg = "#7a88cf", bg = "#1f2335" },
  RevaiStoryBar = { fg = "#e0af68", bold = true },
  RevaiMapNow = { fg = "#e0af68", bold = true },
  RevaiMapDone = { fg = "#9ece6a" },
  RevaiMapLink = { fg = "#565f89" },
  RevaiMapLinkNow = { fg = "#7aa2f7", bold = true },
}

local function apply()
  for name, def in pairs(groups) do
    vim.api.nvim_set_hl(0, name, def)
  end
end

--- Define the groups, and define them again after every `:colorscheme`.
function M.setup()
  apply()
  local group = vim.api.nvim_create_augroup("RevaiReviewColors", { clear = true })
  vim.api.nvim_create_autocmd("ColorScheme", { group = group, callback = apply })
end

return M
