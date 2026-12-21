local util = require("developaa.util")

local M = {}

local SEVERITY_RANK = {
  error = 0,
  warning = 1,
  information = 2,
  hint = 3,
}

local function map_severity(value)
  if value == 1 or value == "error" or value == "ERROR" then
    return "error"
  end
  if value == 2 or value == "warning" or value == "WARN" or value == "WARNING" then
    return "warning"
  end
  if value == 3 or value == "information" or value == "INFO" or value == "INFORMATION" then
    return "information"
  end
  return "hint"
end

local function code_to_string(code)
  if code == nil or code == vim.NIL then
    return nil
  end
  if type(code) == "table" then
    if code.value ~= nil and code.value ~= vim.NIL then
      return util.clamp_string(tostring(code.value), 200)
    end
    return nil
  end
  return util.clamp_string(tostring(code), 200)
end

local function diagnostic_filename(diagnostic)
  if type(diagnostic.filename) == "string" and #diagnostic.filename > 0 then
    return diagnostic.filename
  end
  local bufnr = diagnostic.bufnr
  if type(bufnr) == "number" and vim.api.nvim_buf_is_valid(bufnr) then
    local name = vim.api.nvim_buf_get_name(bufnr)
    if type(name) == "string" and #name > 0 then
      if name:match("^file://") then
        local ok, path = pcall(vim.uri_to_fname, name)
        if ok then
          return path
        end
      end
      return name
    end
  end
  return nil
end

--- Collect diagnostics for open buffers inside the workspace root. Source
--- contents are never read; only diagnostic metadata is included.
function M.collect(root, max_diagnostics)
  local limit = math.min(5000, math.max(1, tonumber(max_diagnostics) or 2000))
  local items = {}
  local ok, diagnostics = pcall(vim.diagnostic.get, nil)
  if not ok or type(diagnostics) ~= "table" then
    return items
  end

  for _, diagnostic in ipairs(diagnostics) do
    if type(diagnostic) == "table" then
      local path = diagnostic_filename(diagnostic)
      local file = path and util.relative_path(root, path) or nil
      local message = util.trim(diagnostic.message)
      if file and #file > 0 and #message > 0 then
        table.insert(items, {
          file = util.clamp_string(file, 1024),
          severity = map_severity(diagnostic.severity),
          code = code_to_string(diagnostic.code),
          source = diagnostic.source ~= nil and diagnostic.source ~= vim.NIL
              and util.clamp_string(tostring(diagnostic.source), 200)
            or nil,
          message = util.clamp_string(message, 2000),
          line = math.max(1, (tonumber(diagnostic.lnum) or 0) + 1),
          column = math.max(1, (tonumber(diagnostic.col) or 0) + 1),
        })
      end
    end
  end

  table.sort(items, function(left, right)
    local severity = SEVERITY_RANK[left.severity] - SEVERITY_RANK[right.severity]
    if severity ~= 0 then
      return severity < 0
    end
    if left.file ~= right.file then
      return left.file < right.file
    end
    if left.line ~= right.line then
      return left.line < right.line
    end
    return left.column < right.column
  end)

  if #items > limit then
    local truncated = {}
    for index = 1, limit do
      truncated[index] = items[index]
    end
    return truncated
  end
  return items
end

return M
