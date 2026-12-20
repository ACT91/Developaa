local util = require("developaa.util")

local M = {}

--- Metadata about the active buffer: workspace-relative path and filetype.
--- Buffer contents are never read.
function M.collect(root, bufnr)
  local updated_at = util.now_iso()
  local target = bufnr or vim.api.nvim_get_current_buf()
  if type(target) ~= "number" or not vim.api.nvim_buf_is_valid(target) then
    return { updatedAt = updated_at }
  end
  local name = vim.api.nvim_buf_get_name(target)
  local relative = util.relative_path(root, name)
  if not relative or #relative == 0 then
    return { updatedAt = updated_at }
  end
  local result = {
    activeFile = util.clamp_string(relative, 1024),
    updatedAt = updated_at,
  }
  local filetype = vim.bo[target].filetype
  if type(filetype) == "string" and #filetype > 0 then
    result.languageId = util.clamp_string(filetype, 100)
  end
  return result
end

return M
