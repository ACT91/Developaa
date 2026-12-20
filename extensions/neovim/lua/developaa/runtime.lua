local util = require("developaa.util")

local M = {}

function M.default_file()
  if util.is_windows then
    local local_app_data = vim.env.LOCALAPPDATA
    if local_app_data and #local_app_data > 0 then
      return util.display_path(local_app_data) .. "\\Developaa\\runtime.json"
    end
    local profile = vim.env.USERPROFILE
    if profile and #profile > 0 then
      return util.display_path(profile) .. "\\AppData\\Local\\Developaa\\runtime.json"
    end
    local temp = vim.env.TEMP or vim.env.TMP or "."
    return util.display_path(temp) .. "\\Developaa\\runtime.json"
  end

  local runtime_dir = vim.env.XDG_RUNTIME_DIR
  if runtime_dir and #runtime_dir > 0 then
    return util.display_path(runtime_dir) .. "/developaa/runtime.json"
  end
  local data_dir = vim.env.XDG_DATA_HOME
  if data_dir and #data_dir > 0 then
    return util.display_path(data_dir) .. "/developaa/runtime.json"
  end
  local home = vim.env.HOME
  if home and #home > 0 then
    return util.display_path(home) .. "/.local/share/developaa/runtime.json"
  end
  local temp = vim.env.TMPDIR or "/tmp"
  return util.display_path(temp) .. "/Developaa/runtime.json"
end

function M.read(file)
  if type(file) ~= "string" or #file == 0 then
    return nil
  end
  local handle = io.open(file, "r")
  if not handle then
    return nil
  end
  local ok, raw = pcall(handle.read, handle, "*a")
  handle:close()
  if not ok or type(raw) ~= "string" then
    return nil
  end
  local decoded_ok, parsed = pcall(vim.json.decode, raw)
  if not decoded_ok or type(parsed) ~= "table" then
    return nil
  end
  if
    type(parsed.endpoint) ~= "string"
    or #parsed.endpoint == 0
    or type(parsed.token) ~= "string"
    or #parsed.token == 0
    or type(parsed.protocolVersion) ~= "string"
  then
    return nil
  end
  return {
    endpoint = parsed.endpoint,
    token = parsed.token,
    pid = parsed.pid,
    protocolVersion = parsed.protocolVersion,
    serverVersion = parsed.serverVersion,
    startedAt = parsed.startedAt,
  }
end

function M.directory_for(file)
  local normalized = util.to_forward_slashes(file or "")
  return normalized:match("^(.*)/[^/]*$") or "."
end

return M
