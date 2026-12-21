if vim.g.loaded_developaa then
  return
end
vim.g.loaded_developaa = 1

if vim.g.developaa_auto_setup == false then
  return
end

require("developaa").setup()
