local activity = require("developaa.collectors.activity")
local Client = require("developaa.client")
local diagnostics = require("developaa.collectors.diagnostics")
local git = require("developaa.collectors.git")
local runtime = require("developaa.runtime")
local util = require("developaa.util")
local workspace = require("developaa.workspace")

local uv = vim.uv or vim.loop

local M = {}

M.VERSION = "0.1.0"

local DEFAULTS = {
  enabled = true,
  auto_connect = true,
  runtime_file = "",
  root_dir = "",
  capture_diagnostics = true,
  capture_git = true,
  capture_activity = true,
  max_diagnostics = 2000,
  diagnostics_debounce_ms = 700,
  git_debounce_ms = 1500,
  activity_debounce_ms = 350,
}

local state = {
  initialized = false,
  config = vim.deepcopy(DEFAULTS),
  client = nil,
  status = { state = "disabled", detail = "Not started" },
  workspace = nil,
  registered_id = nil,
  logs = {},
  debouncers = {},
  augroup = nil,
}

local sync_queue = {
  tasks = {},
  running = false,
}

local function neovim_version()
  local ok, version = pcall(vim.version)
  if ok and type(version) == "table" then
    return string.format("%d.%d.%d", version.major or 0, version.minor or 0, version.patch or 0)
  end
  return "unknown"
end

local function log(line)
  local entry = string.format("[%s] %s", os.date("%H:%M:%S"), tostring(line))
  table.insert(state.logs, entry)
  if #state.logs > 200 then
    table.remove(state.logs, 1)
  end
end

local function capture_log(line)
  log(line)
end

local function runtime_file()
  local configured = util.trim(state.config.runtime_file)
  if #configured > 0 then
    return util.display_path(vim.fn.expand(configured))
  end
  return util.display_path(runtime.default_file())
end

local function is_enabled()
  return state.config.enabled == true
end

local function run_next()
  if sync_queue.running then
    return
  end
  local task = table.remove(sync_queue.tasks, 1)
  if not task then
    return
  end
  sync_queue.running = true
  local finished = false
  local function done()
    if finished then
      return
    end
    finished = true
    sync_queue.running = false
    run_next()
  end
  local ok, err = pcall(task, done)
  if not ok then
    log("Sync failed: " .. util.error_message(err))
    done()
  end
end

local function enqueue(task)
  table.insert(sync_queue.tasks, task)
  if not sync_queue.running then
    run_next()
  end
end

local function clear_queue()
  sync_queue.tasks = {}
end

local function connected_guard()
  return is_enabled()
    and state.client ~= nil
    and state.client:is_connected()
    and state.workspace ~= nil
    and state.registered_id ~= nil
end

local publish_diagnostics
local publish_git
local publish_activity
local register_and_publish

publish_diagnostics = function(done)
  if not connected_guard() or not state.config.capture_diagnostics then
    done()
    return
  end
  local workspace_id = state.registered_id
  local root = state.workspace.root
  local configured = tonumber(state.config.max_diagnostics) or 2000
  local max_diagnostics = math.min(5000, math.max(100, configured))
  local items = diagnostics.collect(root, max_diagnostics)

  state.client:request("diagnostics/publish", {
    workspaceId = workspace_id,
    diagnostics = items,
  }, function(err)
    if err then
      log("Diagnostics publish failed: " .. util.error_message(err))
      done()
      return
    end
    local errors = 0
    local warnings = 0
    for _, item in ipairs(items) do
      if item.severity == "error" then
        errors = errors + 1
      elseif item.severity == "warning" then
        warnings = warnings + 1
      end
    end
    log(string.format("Published %d diagnostics (%d errors, %d warnings)", #items, errors, warnings))
    done()
  end)
end

publish_git = function(done)
  if not connected_guard() or not state.config.capture_git then
    done()
    return
  end
  local workspace_id = state.registered_id
  local root = state.workspace.root
  git.collect(root, function(status)
    if not connected_guard() or state.registered_id ~= workspace_id then
      done()
      return
    end
    state.client:request("git/publish", {
      workspaceId = workspace_id,
      status = status,
    }, function(err)
      if err then
        log("Git publish failed: " .. util.error_message(err))
      elseif status.isRepository then
        log(string.format("Published git status for %s", status.branch or "detached HEAD"))
      else
        log("Published non-repository git status")
      end
      done()
    end)
  end)
end

publish_activity = function(done)
  if not connected_guard() or not state.config.capture_activity then
    done()
    return
  end
  state.client:notify("activity/publish", {
    workspaceId = state.registered_id,
    activity = activity.collect(state.workspace.root),
  })
  done()
end

register_and_publish = function(done)
  if not is_enabled() or not state.client or not state.client:is_connected() then
    done()
    return
  end

  local current = workspace.context(nil, state.config.root_dir)
  state.workspace = current

  local function register()
    local params = {
      workspaceId = current.id,
      path = current.root,
      ide = {
        name = "Neovim",
        version = neovim_version(),
      },
    }
    if current.language then
      params.language = current.language
    end
    if current.framework then
      params.framework = current.framework
    end

    state.client:request("workspace/register", params, function(err, registered)
      if err then
        log("Registration failed: " .. util.error_message(err))
        done()
        return
      end
      if type(registered) ~= "table" or type(registered.id) ~= "string" then
        log("Registration failed: engine returned no workspace id")
        done()
        return
      end
      state.registered_id = registered.id
      log(
        string.format(
          "Registered %s (%s) as %s",
          tostring(registered.name or current.name),
          tostring(registered.language or current.language or "unknown"),
          registered.id
        )
      )
      enqueue(publish_diagnostics)
      enqueue(publish_git)
      enqueue(publish_activity)
      done()
    end)
  end

  if state.registered_id and state.registered_id ~= current.id then
    local previous = state.registered_id
    state.client:request("workspace/unregister", { workspaceId = previous }, function(err)
      if err then
        log("Could not unregister previous workspace: " .. util.error_message(err))
      else
        log("Unregistered previous workspace " .. previous)
      end
      state.registered_id = nil
      register()
    end)
  else
    register()
  end
end

local function clear_debouncers()
  for _, entry in pairs(state.debouncers) do
    if entry.timer then
      util.close_timer(entry.timer)
      entry.timer = nil
    end
  end
  state.debouncers = {}
end

local function debounce(name, delay_ms, fn)
  return function()
    local entry = state.debouncers[name]
    if not entry then
      entry = {}
      state.debouncers[name] = entry
    end
    if entry.timer then
      util.close_timer(entry.timer)
      entry.timer = nil
    end
    local timer = uv.new_timer()
    entry.timer = timer
    timer:start(delay_ms, 0, function()
      vim.schedule(function()
        if entry.timer ~= timer then
          return
        end
        entry.timer = nil
        util.close_timer(timer)
        fn()
      end)
    end)
  end
end

local schedule_diagnostics
local schedule_git
local schedule_activity

local function schedule_known_workspace_change()
  if not is_enabled() or not state.client or not state.client:is_connected() then
    return
  end
  local current = workspace.context(nil, state.config.root_dir)
  if not state.workspace or state.workspace.root ~= current.root then
    enqueue(register_and_publish)
  end
end

local function setup_autocmds()
  local group = vim.api.nvim_create_augroup("Developaa", { clear = true })
  state.augroup = group

  vim.api.nvim_create_autocmd("DiagnosticChanged", {
    group = group,
    callback = function()
      schedule_diagnostics()
    end,
  })
  vim.api.nvim_create_autocmd("BufWritePost", {
    group = group,
    callback = function()
      schedule_diagnostics()
      schedule_git()
    end,
  })
  vim.api.nvim_create_autocmd("BufEnter", {
    group = group,
    callback = function()
      schedule_activity()
      schedule_known_workspace_change()
    end,
  })
  vim.api.nvim_create_autocmd("DirChanged", {
    group = group,
    callback = function()
      enqueue(register_and_publish)
    end,
  })
  vim.api.nvim_create_autocmd("VimLeavePre", {
    group = group,
    callback = function()
      M.stop()
    end,
  })
end

local function setup_commands()
  local function define(name, fn, desc)
    pcall(vim.api.nvim_del_user_command, name)
    vim.api.nvim_create_user_command(name, fn, { desc = desc, force = true })
  end
  define("DevelopaaReconnect", function()
    M.reconnect()
  end, "Reconnect to the Developaa desktop app")
  define("DevelopaaStatus", function()
    M.show_status()
  end, "Show the Developaa connector status")
  define("DevelopaaLog", function()
    M.show_log()
  end, "Show the local Developaa connector log")
  define("DevelopaaStop", function()
    M.stop()
  end, "Disconnect the Developaa connector")
  define("DevelopaaStart", function()
    M.start()
  end, "Connect the Developaa connector")
end

local function teardown()
  clear_queue()
  clear_debouncers()
  if state.client then
    state.client:stop()
    state.client = nil
  end
  if state.augroup then
    pcall(vim.api.nvim_del_augroup_by_id, state.augroup)
    state.augroup = nil
  end
  state.initialized = false
  state.registered_id = nil
  state.workspace = nil
end

function M.setup(options)
  options = options or {}
  if state.initialized then
    teardown()
  end

  local config = vim.deepcopy(DEFAULTS)
  for key, value in pairs(options) do
    if DEFAULTS[key] ~= nil then
      config[key] = value
    end
  end
  config.enabled = config.enabled ~= false
  config.auto_connect = config.auto_connect ~= false
  config.capture_diagnostics = config.capture_diagnostics ~= false
  config.capture_git = config.capture_git ~= false
  config.capture_activity = config.capture_activity ~= false
  config.max_diagnostics = math.min(5000, math.max(100, tonumber(config.max_diagnostics) or 2000))
  config.diagnostics_debounce_ms = math.max(0, tonumber(config.diagnostics_debounce_ms) or 700)
  config.git_debounce_ms = math.max(0, tonumber(config.git_debounce_ms) or 1500)
  config.activity_debounce_ms = math.max(0, tonumber(config.activity_debounce_ms) or 350)
  state.config = config
  state.logs = {}
  state.status = { state = "disabled", detail = "Not started" }
  state.registered_id = nil
  state.workspace = nil
  sync_queue.tasks = {}
  sync_queue.running = false

  log(string.format("Activating Developaa Neovim connector %s", M.VERSION))
  log("Runtime handshake: " .. runtime_file())
  log("Privacy: source contents, terminal output, and env files are never sent.")

  schedule_diagnostics = debounce("diagnostics", config.diagnostics_debounce_ms, function()
    enqueue(publish_diagnostics)
  end)
  schedule_git = debounce("git", config.git_debounce_ms, function()
    enqueue(publish_git)
  end)
  schedule_activity = debounce("activity", config.activity_debounce_ms, function()
    if not is_enabled() or not state.client or not state.client:is_connected() then
      return
    end
    local current = workspace.context(nil, state.config.root_dir)
    if state.workspace and state.workspace.root ~= current.root then
      enqueue(register_and_publish)
    else
      enqueue(publish_activity)
    end
  end)

  if state.config.enabled and state.config.auto_connect then
    state.client = Client.new({
      log = capture_log,
      on_status = function(status)
        state.status = status
        if status.state == "connected" then
          enqueue(register_and_publish)
        end
      end,
      runtime_file = runtime_file,
    })
  end

  state.initialized = true
  setup_autocmds()
  setup_commands()

  if not state.config.enabled then
    state.status = { state = "disabled", detail = "Disabled in settings" }
  elseif not state.config.auto_connect then
    state.status = { state = "waiting", detail = "Auto-connect is disabled" }
  else
    state.client:start()
  end

  return M
end

function M.start()
  if not state.initialized then
    return
  end
  if not state.config.enabled then
    state.status = { state = "disabled", detail = "Disabled in settings" }
    log("Connector is disabled in configuration")
    return
  end
  if not state.client then
    state.client = Client.new({
      log = capture_log,
      on_status = function(status)
        state.status = status
        if status.state == "connected" then
          enqueue(register_and_publish)
        end
      end,
      runtime_file = runtime_file,
    })
  end
  state.client:reconnect()
end

function M.stop()
  clear_debouncers()
  if state.client then
    state.client:stop()
  end
  state.status = { state = "disabled", detail = "Disconnected" }
  clear_queue()
end

function M.reconnect()
  if not state.initialized then
    return
  end
  if not state.config.enabled then
    state.status = { state = "disabled", detail = "Disabled in settings" }
    log("Connector is disabled in configuration")
    return
  end
  log("Reconnect requested")
  if state.client then
    state.client:reconnect()
  else
    M.start()
  end
end

function M.status()
  local capabilities = state.client and state.client:server_capabilities() or nil
  return {
    state = state.status and state.status.state or "disabled",
    detail = state.status and state.status.detail or "",
    endpoint = (state.client and state.client:endpoint()) or (state.status and state.status.endpoint) or nil,
    runtime_file = runtime_file(),
    server_version = state.client and state.client:connected_server_version() or nil,
    protocol_version = state.client and state.client:negotiated_protocol() or nil,
    capabilities = capabilities,
    workspace = state.workspace,
    connected = state.client ~= nil and state.client:is_connected(),
  }
end

function M.show_status()
  local snapshot = M.status()
  local capabilities = snapshot.capabilities
  local capability_text = capabilities and Client.describe_capabilities(capabilities) or "not negotiated"
  local workspace_text = snapshot.workspace
      and string.format("%s (%s)", snapshot.workspace.name, snapshot.workspace.language or "unknown")
    or "none open"
  local lines = {
    "Status: " .. tostring(snapshot.detail),
    "Endpoint: " .. tostring(snapshot.endpoint or "not connected"),
    "Runtime file: " .. tostring(snapshot.runtime_file),
    "Server: " .. tostring(snapshot.server_version or "unknown"),
    string.format("Protocol: %s (connector 1.0)", tostring(snapshot.protocol_version or "not negotiated")),
    "Capabilities: " .. capability_text,
    "Workspace: " .. workspace_text,
    "",
    "Developaa only sends metadata, diagnostics, git state, and the active file path.",
    "Source contents, terminal output, and env files are never transmitted.",
  }
  local text = table.concat(lines, "\n")
  vim.notify(text, vim.log.levels.INFO)
  return text
end

function M.log_lines()
  local copy = {}
  for index, line in ipairs(state.logs) do
    copy[index] = line
  end
  return copy
end

function M.show_log()
  local lines = #state.logs > 0 and state.logs or { "(no log entries)" }
  local buffer = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, lines)
  vim.bo[buffer].modifiable = false
  vim.bo[buffer].filetype = "text"
  vim.cmd("botright split")
  vim.api.nvim_win_set_buf(0, buffer)
  return buffer
end

return M
