local util = require("developaa.util")

local M = {}

local MAX_CHANGED_FILES = 200
local MAX_OUTPUT_BYTES = 4 * 1024 * 1024
local GIT_TIMEOUT_MS = 8000

function M.empty_status(collected_at)
  return {
    isRepository = false,
    ahead = 0,
    behind = 0,
    staged = 0,
    modified = 0,
    untracked = 0,
    deleted = 0,
    renamed = 0,
    changedFiles = {},
    collectedAt = collected_at or util.now_iso(),
  }
end

local function split_fields(line)
  local fields = {}
  for field in string.gmatch(line, "[^ ]+") do
    table.insert(fields, field)
  end
  return fields
end

local function changed_path(kind, fields, line)
  local value
  if kind == "1" then
    local parts = {}
    for index = 9, #fields do
      table.insert(parts, fields[index])
    end
    value = table.concat(parts, " ")
  elseif kind == "2" then
    local parts = {}
    for index = 10, #fields do
      table.insert(parts, fields[index])
    end
    value = table.concat(parts, " ")
    local tab = string.find(value, "\t", 1, true)
    if tab then
      value = string.sub(value, 1, tab - 1)
    end
  elseif kind == "u" then
    local parts = {}
    for index = 11, #fields do
      table.insert(parts, fields[index])
    end
    value = table.concat(parts, " ")
  else
    value = util.trim(string.sub(line, 3))
  end
  if type(value) ~= "string" or #value == 0 then
    return nil
  end
  return value
end

function M.parse_git_status(output, collected_at)
  local status = M.empty_status(collected_at)
  status.isRepository = true
  local changed = {}
  local seen = {}

  local function add_changed(path)
    if type(path) == "string" and #path > 0 and not seen[path] then
      seen[path] = true
      table.insert(changed, path)
    end
  end

  for raw_line in tostring(output or ""):gmatch("[^\r\n]+") do
    local line = raw_line
    if line:sub(1, 14) == "# branch.head " then
      local branch = line:sub(15)
      if branch ~= "(detached)" then
        status.branch = branch
      end
    elseif line:sub(1, 18) == "# branch.upstream " then
      local upstream = line:sub(19)
      if upstream ~= "(gone)" then
        status.upstream = upstream
      end
    elseif line:sub(1, 12) == "# branch.ab " then
      for part in string.gmatch(line:sub(13), "%S+") do
        if part:sub(1, 1) == "+" then
          status.ahead = tonumber(part:sub(2)) or 0
        elseif part:sub(1, 1) == "-" then
          status.behind = tonumber(part:sub(2)) or 0
        end
      end
    elseif line:sub(1, 1) ~= "#" then
      if line:sub(1, 2) == "? " then
        status.untracked = status.untracked + 1
        add_changed(line:sub(3))
      elseif line:sub(1, 2) ~= "! " and #line > 0 then
        local fields = split_fields(line)
        local kind = fields[1]
        local xy = fields[2] or ".."
        local staged = xy:sub(1, 1)
        local unstaged = xy:sub(2, 2)
        if staged ~= "." then
          status.staged = status.staged + 1
          if staged == "R" then
            status.renamed = status.renamed + 1
          end
        end
        if unstaged == "M" or unstaged == "T" then
          status.modified = status.modified + 1
        elseif unstaged == "D" then
          status.deleted = status.deleted + 1
        elseif unstaged == "R" then
          status.renamed = status.renamed + 1
        end
        if kind == "u" then
          status.modified = status.modified + 1
        end
        add_changed(changed_path(kind, fields, line))
      end
    end
  end

  for index = 1, math.min(#changed, MAX_CHANGED_FILES) do
    status.changedFiles[index] = changed[index]
  end
  return status
end

--- Run a fixed, read-only `git status --porcelain=v2` command with no shell,
--- no optional locks, a timeout, and bounded output. Never runs while a
--- previous collection is active.
function M.collect(root, callback)
  local collected_at = util.now_iso()
  if type(vim.system) ~= "function" then
    callback(M.empty_status(collected_at))
    return
  end

  local command = {
    "git",
    "--no-optional-locks",
    "-C",
    root,
    "status",
    "--porcelain=v2",
    "--branch",
    "--untracked-files=normal",
  }
  local done = false
  local function finish(status)
    if done then
      return
    end
    done = true
    callback(status)
  end

  local ok, _ = pcall(vim.system, command, {
    text = true,
    timeout = GIT_TIMEOUT_MS,
  }, function(obj)
    vim.schedule(function()
      local finished_at = util.now_iso()
      local stdout = obj and obj.stdout or ""
      local stderr = obj and obj.stderr or ""
      if type(stdout) == "table" then
        stdout = table.concat(stdout, "\n")
      end
      if type(stderr) == "table" then
        stderr = table.concat(stderr, "\n")
      end
      if #stdout > MAX_OUTPUT_BYTES then
        stdout = string.sub(stdout, 1, MAX_OUTPUT_BYTES)
      end
      local not_repo = string.find(stderr, "not a git repository", 1, true) ~= nil
      if obj and obj.code == 0 and #stdout > 0 then
        finish(M.parse_git_status(stdout, finished_at))
      elseif #stdout > 0 and not not_repo then
        finish(M.parse_git_status(stdout, finished_at))
      else
        finish(M.empty_status(finished_at))
      end
    end)
  end)

  if not ok then
    finish(M.empty_status(collected_at))
  end
end

return M
