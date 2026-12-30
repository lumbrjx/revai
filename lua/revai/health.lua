local M = {}

function M.check()
  vim.health.start("revai")

  if vim.fn.has("nvim-0.10") == 1 then
    vim.health.ok("NeoVim is 0.10 or newer")
  else
    vim.health.error("NeoVim 0.10 or newer is needed", { "Update NeoVim" })
  end

  if vim.fn.executable("revai") == 1 then
    vim.health.ok("`revai` found on PATH: " .. vim.fn.exepath("revai"))
  else
    vim.health.error("`revai` was not found on PATH", { "Run `cargo install --path .` in the revai repo" })
  end
end

return M
