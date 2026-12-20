local runtime = require("developaa.runtime")
local util = require("developaa.util")

local uv = vim.uv or vim.loop

local M = {}

M.PROTOCOL_VERSION = "1.0"
M.SUPPORTED_PROTOCOL_VERSIONS = { "1.0" }

local MAX_FRAME_BYTES = 8 * 1024 * 1024
local MAX_WRITE_BUFFER_BYTES = 8 * 1024 * 1024
local MAX_RATE_LIMIT_RETRIES = 2
local MIN_RETRY_AFTER_MS = 10
local MAX_RETRY_AFTER_MS = 5000
local REQUIRED_SERVER_METHODS = {
  "workspace/register",
  "workspace/unregister",
  "diagnostics/publish",
  "git/publish",
  "activity/publish",
}

local Client = {}
Client.__index = Client

local function empty_object()
  return vim.empty_dict()
end

local function neovim_version()
  local ok, version = pcall(vim.version)
  if ok and type(version) == "table" then
    return string.format("%d.%d.%d", version.major or 0, version.minor or 0, version.patch or 0)
  end
  return "0.10.0"
end

local function client_error(message)
  return message
end

local function parse_rpc_error(payload)
  local data = nil
  if type(payload) == "table" and type(payload.data) == "table" then
    data = payload.data
  end
  local code = type(payload) == "table" and payload.code or nil
  local rpc_message = type(payload) == "table" and tostring(payload.message or "RPC error")
    or tostring(payload)
  local err = {
    code = code,
    rpc_message = rpc_message,
    message = string.format("%s (%s)", rpc_message, tostring(code)),
    data = data,
    kind = data and data.kind or nil,
    retryable = data ~= nil and data.retryable == true,
  }
  if data and type(data.retryAfterMs) == "number" then
    err.retryAfterMs = data.retryAfterMs
  end
  return err
end

local function is_rpc_error(err)
  return type(err) == "table" and err.code ~= nil
end

local function describe_rpc_error(context, err)
  if is_rpc_error(err) and err.kind == "unsupported_version" then
    local supported = {}
    if type(err.data) == "table" and type(err.data.supportedVersions) == "table" then
      for _, version in ipairs(err.data.supportedVersions) do
        if type(version) == "string" then
          table.insert(supported, version)
        end
      end
    end
    local engine_supported = #supported > 0 and table.concat(supported, ", ") or "none advertised"
    return string.format(
      "%s: incompatible protocol version (engine supports %s; connector supports %s)",
      context,
      engine_supported,
      table.concat(M.SUPPORTED_PROTOCOL_VERSIONS, ", ")
    )
  end
  return string.format("%s: %s", context, util.error_message(err))
end

local function describe_capabilities(capabilities)
  local features = {}
  if capabilities.diagnostics then
    table.insert(features, "diagnostics")
  end
  if capabilities.git then
    table.insert(features, "git")
  end
  if capabilities.activity then
    table.insert(features, "activity")
  end
  if capabilities.analysis then
    table.insert(features, "analysis")
  end
  if capabilities.liveUpdates then
    table.insert(features, "liveUpdates")
  end
  local feature_text = #features > 0 and table.concat(features, ", ") or "no feature flags"
  local count = #(capabilities.supportedMethods or {})
  local rate_limit = ""
  if capabilities.rateLimit then
    rate_limit = string.format(
      "; rateLimit %s/s burst %s",
      tostring(capabilities.rateLimit.requestsPerSecond),
      tostring(capabilities.rateLimit.burst)
    )
  end
  return string.format("%s; %d advertised methods%s", feature_text, count, rate_limit)
end

M.describe_capabilities = describe_capabilities

function Client.new(options)
  options = options or {}
  local self = setmetatable({
    log = options.log or function() end,
    on_status = options.on_status or function() end,
    runtime_file = options.runtime_file or runtime.default_file,
    handshake_timeout_ms = options.handshake_timeout_ms or 8000,
    request_timeout_ms = options.request_timeout_ms or 8000,
    ping_interval_ms = options.ping_interval_ms or 30000,
    ping_timeout_ms = options.ping_timeout_ms or 5000,
    retry_base_ms = options.retry_base_ms or 2000,
    retry_max_ms = options.retry_max_ms or 10000,
  }, Client)

  self.stopped = true
  self.connecting = false
  self.connected = false
  self.pipe = nil
  self.buffer = ""
  self.queued_bytes = 0
  self.next_id = 1
  self.pending = {}
  self.retry_tasks = {}
  self.retry_timer = nil
  self.ping_timer = nil
  self.runtime = nil
  self.initialized = nil
  self.retry_delay_ms = self.retry_base_ms
  return self
end

function Client:_log(line)
  local ok, err = pcall(self.log, line)
  if not ok then
    -- Logging must never break the protocol loop.
    pcall(function()
      self.log("Developaa log callback failed: " .. util.error_message(err))
    end)
  end
end

function Client:_set_status(state, detail, endpoint, server_version, protocol_version)
  self.status = {
    state = state,
    detail = detail,
    endpoint = endpoint or (self.runtime and self.runtime.endpoint),
    server_version = server_version
      or (self.initialized and self.initialized.serverVersion)
      or (self.runtime and self.runtime.serverVersion),
    protocol_version = protocol_version
      or (self.initialized and self.initialized.protocolVersion),
  }
  local ok, err = pcall(self.on_status, self.status)
  if not ok then
    self:_log("Status callback failed: " .. util.error_message(err))
  end
end

function Client:is_connected()
  return self.connected and self.pipe ~= nil and self.initialized ~= nil
end

function Client:endpoint()
  return self.runtime and self.runtime.endpoint or nil
end

function Client:runtime_file_path()
  if type(self.runtime_file) == "function" then
    return self.runtime_file()
  end
  return self.runtime_file
end

function Client:connected_server_version()
  if self.initialized then
    return self.initialized.serverVersion
  end
  return self.runtime and self.runtime.serverVersion or nil
end

function Client:negotiated_protocol()
  return self.initialized and self.initialized.protocolVersion or nil
end

function Client:server_capabilities()
  return self.initialized and self.initialized.capabilities or nil
end

function Client:connection_id()
  return self.initialized and self.initialized.connectionId or nil
end

function Client:start()
  if not self.stopped then
    return
  end
  self.stopped = false
  self.retry_delay_ms = self.retry_base_ms
  self:_connect()
end

function Client:stop()
  self.stopped = true
  self:_clear_retry()
  self:_clear_ping()
  self:_destroy_pipe()
  local stopped_error = client_error("Developaa connection stopped")
  self:_reject_pending(stopped_error)
  self:_cancel_retry_tasks(stopped_error)
  self:_set_status("disabled", "Disconnected")
end

function Client:reconnect()
  self.stopped = false
  self.retry_delay_ms = self.retry_base_ms
  self:_clear_retry()
  self:_clear_ping()
  self:_destroy_pipe()
  local reconnect_error = client_error("Developaa reconnect requested")
  self:_reject_pending(reconnect_error)
  self:_cancel_retry_tasks(reconnect_error)
  self:_connect()
end

function Client:_connect()
  if self.stopped or self.connecting or self.pipe ~= nil then
    return
  end

  local runtime_info = runtime.read(self:runtime_file_path())
  if not runtime_info then
    self:_set_status("waiting", "Waiting for Developaa Desktop to start")
    self:_schedule_retry(self.retry_delay_ms)
    return
  end

  self.runtime = runtime_info
  self.connecting = true
  self:_set_status("connecting", "Connecting...", runtime_info.endpoint)

  local pipe = uv.new_pipe(false)
  self.pipe = pipe

  local function fail_connect(err)
    if self.pipe ~= pipe then
      return
    end
    self.connecting = false
    self.pipe = nil
    if pipe then
      pcall(function()
        pipe:close()
      end)
    end
    self:_log("Connection error: " .. util.error_message(err))
    if self.stopped then
      return
    end
    self:_set_status("waiting", "Waiting for Developaa Desktop", runtime_info.endpoint)
    self:_schedule_retry_and_backoff()
  end

  local ok, connect_err = pcall(function()
    pipe:connect(runtime_info.endpoint, function(err)
      vim.schedule(function()
        if self.pipe ~= pipe then
          return
        end
        if err then
          fail_connect(err)
          return
        end
        self.connecting = false
        self:_log("Connected to " .. runtime_info.endpoint)
        local started = pcall(function()
          pipe:read_start(function(read_err, data)
            vim.schedule(function()
              if self.pipe ~= pipe then
                return
              end
              if read_err then
                self:_log("Connection error: " .. util.error_message(read_err))
                self:_handle_socket_closed(pipe)
                return
              end
              if data then
                self:_on_data(pipe, data)
              else
                self:_handle_socket_closed(pipe)
              end
            end)
          end)
        end)
        if not started then
          self:_log("Connection error: could not start reading from the local endpoint")
          self:_handle_socket_closed(pipe)
          return
        end
        self:_send_initialize(pipe, runtime_info)
      end)
    end)
  end)
  if not ok then
    fail_connect(connect_err)
  end
end

function Client:_destroy_pipe()
  local pipe = self.pipe
  self.pipe = nil
  self.connected = false
  self.connecting = false
  self.initialized = nil
  self.buffer = ""
  self.queued_bytes = 0
  self:_clear_ping()
  if pipe then
    pcall(function()
      pipe:read_stop()
    end)
    local ok, closing = pcall(function()
      return pipe:is_closing()
    end)
    if ok and not closing then
      pcall(function()
        pipe:close()
      end)
    end
  end
end

function Client:_handle_socket_closed(pipe)
  if self.pipe ~= pipe then
    return
  end
  local was_connected = self.connected
  self:_destroy_pipe()
  self:_reject_pending(client_error("Developaa connection closed"))
  if self.stopped then
    return
  end
  local detail = was_connected and "Disconnected from Developaa Desktop" or "Waiting for Developaa Desktop"
  self:_set_status("waiting", detail, self.runtime and self.runtime.endpoint)
  self:_schedule_retry_and_backoff()
end

function Client:_abort_connection(pipe, detail)
  if self.pipe ~= pipe then
    return
  end
  self:_destroy_pipe()
  self:_reject_pending(client_error(detail))
  if self.stopped then
    return
  end
  self:_set_status("waiting", detail, self.runtime and self.runtime.endpoint)
  self:_schedule_retry_and_backoff()
end

function Client:_fail_handshake(pipe, detail)
  if self.pipe ~= pipe then
    return
  end
  self:_log(detail)
  self:_destroy_pipe()
  self:_reject_pending(client_error(detail))
  if self.stopped then
    return
  end
  self:_set_status("error", detail, self.runtime and self.runtime.endpoint)
  self:_schedule_retry_and_backoff()
end

function Client:_reject_pending(err)
  local pending = self.pending
  self.pending = {}
  for _, entry in pairs(pending) do
    util.close_timer(entry.timer)
    entry.timer = nil
    if entry.callback then
      local ok, callback_err = pcall(entry.callback, err, nil)
      if not ok then
        self:_log("Pending callback failed: " .. util.error_message(callback_err))
      end
    end
  end
end

function Client:_cancel_retry_tasks(err)
  local tasks = self.retry_tasks
  self.retry_tasks = {}
  for _, entry in ipairs(tasks) do
    entry.cancelled = true
    util.close_timer(entry.timer)
    if entry.callback then
      local ok, callback_err = pcall(entry.callback, err, nil)
      if not ok then
        self:_log("Retry callback failed: " .. util.error_message(callback_err))
      end
    end
  end
end

function Client:_remove_retry_task(entry)
  for index, candidate in ipairs(self.retry_tasks) do
    if candidate == entry then
      table.remove(self.retry_tasks, index)
      return
    end
  end
end

function Client:_schedule_retry(delay_ms)
  if self.stopped or self.retry_timer then
    return
  end
  local timer = uv.new_timer()
  self.retry_timer = timer
  timer:start(delay_ms, 0, function()
    vim.schedule(function()
      if self.retry_timer ~= timer then
        return
      end
      self.retry_timer = nil
      util.close_timer(timer)
      self:_connect()
    end)
  end)
end

function Client:_clear_retry()
  local timer = self.retry_timer
  self.retry_timer = nil
  util.close_timer(timer)
end

function Client:_schedule_retry_and_backoff()
  if self.stopped then
    return
  end
  self:_schedule_retry(self.retry_delay_ms)
  self.retry_delay_ms = math.min(self.retry_delay_ms * 2, self.retry_max_ms)
end

function Client:_write(pipe, value)
  if self.pipe ~= pipe or pipe == nil then
    return false
  end
  local encoded_ok, encoded = pcall(vim.json.encode, value)
  if not encoded_ok or type(encoded) ~= "string" then
    self:_log("Dropping connection: could not encode outgoing frame")
    self:_abort_connection(pipe, "Could not encode outgoing frame; reconnecting")
    return false
  end
  local frame = encoded .. "\n"
  local frame_bytes = #frame
  if frame_bytes > MAX_FRAME_BYTES then
    self:_log("Dropping connection: outgoing frame exceeds the 8 MiB limit")
    self:_abort_connection(pipe, "Outgoing frame exceeded the frame limit; reconnecting")
    return false
  end
  if self.queued_bytes + frame_bytes > MAX_WRITE_BUFFER_BYTES then
    self:_log("Dropping connection: outgoing buffer exceeded the 8 MiB limit")
    self:_abort_connection(pipe, "Connection backpressure limit exceeded; reconnecting")
    return false
  end

  self.queued_bytes = self.queued_bytes + frame_bytes
  local write_cb = function(err)
    vim.schedule(function()
      self.queued_bytes = math.max(0, self.queued_bytes - frame_bytes)
      if err and self.pipe == pipe then
        self:_log("Connection error: " .. util.error_message(err))
        self:_abort_connection(pipe, "Connection write failed; reconnecting")
      end
    end)
  end
  local ok, write_err = pcall(function()
    pipe:write(frame, write_cb)
  end)
  if not ok then
    self.queued_bytes = math.max(0, self.queued_bytes - frame_bytes)
    self:_log("Connection error: " .. util.error_message(write_err))
    self:_abort_connection(pipe, "Connection write failed; reconnecting")
    return false
  end
  return true
end

function Client:_parse_initialize_result(value)
  if type(value) ~= "table" then
    error("initialize result was not an object")
  end
  local protocol_version = value.protocolVersion
  local supported = false
  if type(protocol_version) == "string" then
    for _, candidate in ipairs(M.SUPPORTED_PROTOCOL_VERSIONS) do
      if candidate == protocol_version then
        supported = true
        break
      end
    end
  end
  if not supported then
    error(
      string.format(
        "Incompatible engine protocol version %s; connector supports %s",
        tostring(protocol_version),
        table.concat(M.SUPPORTED_PROTOCOL_VERSIONS, ", ")
      )
    )
  end
  if type(value.serverVersion) ~= "string" or #value.serverVersion == 0 then
    error("initialize result is missing serverVersion")
  end
  if type(value.connectionId) ~= "string" or #value.connectionId == 0 then
    error("initialize result is missing connectionId")
  end
  if type(value.capabilities) ~= "table" then
    error("initialize result is missing capabilities")
  end
  local raw = value.capabilities
  local supported_methods = {}
  if type(raw.supportedMethods) == "table" then
    for _, method in ipairs(raw.supportedMethods) do
      if type(method) == "string" then
        table.insert(supported_methods, method)
      end
    end
  end
  local capabilities = {
    diagnostics = raw.diagnostics == true,
    git = raw.git == true,
    activity = raw.activity == true,
    analysis = raw.analysis == true,
    liveUpdates = raw.liveUpdates == true,
    supportedMethods = supported_methods,
  }
  if
    type(raw.rateLimit) == "table"
    and type(raw.rateLimit.burst) == "number"
    and type(raw.rateLimit.requestsPerSecond) == "number"
  then
    capabilities.rateLimit = {
      burst = raw.rateLimit.burst,
      requestsPerSecond = raw.rateLimit.requestsPerSecond,
    }
  end

  if #supported_methods > 0 then
    local missing = {}
    for _, required in ipairs(REQUIRED_SERVER_METHODS) do
      local found = false
      for _, method in ipairs(supported_methods) do
        if method == required then
          found = true
          break
        end
      end
      if not found then
        table.insert(missing, required)
      end
    end
    if #missing > 0 then
      error("Engine does not support required connector method(s): " .. table.concat(missing, ", "))
    end
  end

  local missing_capabilities = {}
  if not capabilities.diagnostics then
    table.insert(missing_capabilities, "diagnostics")
  end
  if not capabilities.git then
    table.insert(missing_capabilities, "git")
  end
  if not capabilities.activity then
    table.insert(missing_capabilities, "activity")
  end
  if #missing_capabilities > 0 then
    error("Engine does not advertise required capabilities: " .. table.concat(missing_capabilities, ", "))
  end

  return {
    protocolVersion = protocol_version,
    serverVersion = value.serverVersion,
    capabilities = capabilities,
    connectionId = value.connectionId,
  }
end

function Client:_send_initialize(pipe, runtime_info)
  local id = self.next_id
  self.next_id = id + 1
  local entry = { method = "initialize" }
  self.pending[id] = entry

  local timer = uv.new_timer()
  entry.timer = timer
  timer:start(self.handshake_timeout_ms, 0, function()
    vim.schedule(function()
      if self.pending[id] ~= entry then
        return
      end
      self.pending[id] = nil
      util.close_timer(timer)
      self:_log("Developaa handshake timed out")
      self:_fail_handshake(pipe, "Handshake timed out")
    end)
  end)

  entry.callback = function(rpc_err, response)
    if self.pipe ~= pipe then
      return
    end
    if rpc_err then
      self:_fail_handshake(pipe, describe_rpc_error("Handshake rejected", rpc_err))
      return
    end
    local parsed_ok, result = pcall(self._parse_initialize_result, self, response)
    if not parsed_ok then
      self:_fail_handshake(pipe, "Engine handshake rejected: " .. util.error_message(result))
      return
    end
    self.initialized = result
    self.connected = true
    self.retry_delay_ms = self.retry_base_ms
    self:_set_status("connected", "Connected", runtime_info.endpoint, result.serverVersion, result.protocolVersion)
    self:_start_ping()
    self:_log(
      string.format(
        "Handshake complete (protocol %s, server %s, %s)",
        result.protocolVersion,
        result.serverVersion,
        describe_capabilities(result.capabilities)
      )
    )
  end

  local sent = self:_write(pipe, {
    jsonrpc = "2.0",
    id = id,
    method = "initialize",
    params = {
      token = runtime_info.token,
      protocolVersion = M.PROTOCOL_VERSION,
      supportedProtocolVersions = M.SUPPORTED_PROTOCOL_VERSIONS,
      client = {
        name = "Neovim",
        version = neovim_version(),
        kind = "ide",
      },
    },
  })
  if not sent then
    local pending_entry = self.pending[id]
    if pending_entry then
      self.pending[id] = nil
      util.close_timer(pending_entry.timer)
      self:_fail_handshake(pipe, "Handshake could not be sent")
    end
  end
end

function Client:_assert_method_supported(method)
  if method == "initialize" then
    return
  end
  local capabilities = self.initialized and self.initialized.capabilities
  local supported = capabilities and capabilities.supportedMethods or {}
  if #supported > 0 then
    for _, candidate in ipairs(supported) do
      if candidate == method then
        return
      end
    end
    error("Connected engine does not support method: " .. tostring(method))
  end
end

function Client:_send_request(method, params, timeout_ms, on_done)
  if not self:is_connected() or not self.pipe then
    on_done(client_error("Not connected to Developaa"), nil)
    return
  end
  local supported_ok, supported_err = pcall(self._assert_method_supported, self, method)
  if not supported_ok then
    on_done(util.error_message(supported_err), nil)
    return
  end

  local pipe = self.pipe
  local id = self.next_id
  self.next_id = id + 1
  local entry = {
    method = method,
    callback = on_done,
  }
  self.pending[id] = entry

  local timer = uv.new_timer()
  entry.timer = timer
  timer:start(timeout_ms, 0, function()
    vim.schedule(function()
      if self.pending[id] ~= entry then
        return
      end
      self.pending[id] = nil
      util.close_timer(timer)
      entry.timer = nil
      on_done(client_error(string.format("Developaa request timed out: %s", method)), nil)
    end)
  end)

  local sent = self:_write(pipe, {
    jsonrpc = "2.0",
    id = id,
    method = method,
    params = params or empty_object(),
  })
  if not sent then
    local pending_entry = self.pending[id]
    if pending_entry then
      self.pending[id] = nil
      util.close_timer(pending_entry.timer)
      pending_entry.timer = nil
      on_done(client_error("Developaa connection is not writable"), nil)
    end
  end
end

function Client:_request_with_retry(method, params, timeout_ms, attempt, callback)
  self:_send_request(method, params, timeout_ms, function(err, result)
    if
      is_rpc_error(err)
      and err.kind == "rate_limited"
      and err.retryable == true
      and attempt < MAX_RATE_LIMIT_RETRIES
      and not self.stopped
    then
      local retry_after_ms = type(err.retryAfterMs) == "number" and err.retryAfterMs or MIN_RETRY_AFTER_MS * 10
      local delay_ms = math.min(math.max(retry_after_ms, MIN_RETRY_AFTER_MS), MAX_RETRY_AFTER_MS)
      self:_log(
        string.format(
          "Rate limited on %s; retrying in %d ms (retry %d/%d)",
          method,
          delay_ms,
          attempt + 1,
          MAX_RATE_LIMIT_RETRIES
        )
      )
      local timer = uv.new_timer()
      local entry = { timer = timer, callback = callback }
      table.insert(self.retry_tasks, entry)
      timer:start(delay_ms, 0, function()
        vim.schedule(function()
          if entry.cancelled then
            return
          end
          self:_remove_retry_task(entry)
          if self.retry_timer == nil then
            -- Keep the timer handle valid until this callback completes.
          end
          util.close_timer(timer)
          if self.stopped then
            callback(client_error("Developaa connection stopped"), nil)
            return
          end
          if not self:is_connected() then
            callback(client_error("Not connected to Developaa"), nil)
            return
          end
          self:_request_with_retry(method, params, timeout_ms, attempt + 1, callback)
        end)
      end)
      return
    end
    callback(err, result)
  end)
end

function Client:request(method, params, callback, timeout_ms)
  if type(callback) ~= "function" then
    callback = function() end
  end
  timeout_ms = timeout_ms or self.request_timeout_ms
  self:_request_with_retry(method, params or empty_object(), timeout_ms, 0, callback)
end

function Client:notify(method, params)
  if not self:is_connected() or not self.pipe then
    return
  end
  local supported_ok, supported_err = pcall(self._assert_method_supported, self, method)
  if not supported_ok then
    self:_log(util.error_message(supported_err))
    return
  end
  self:_write(self.pipe, {
    jsonrpc = "2.0",
    method = method,
    params = params or empty_object(),
  })
end

function Client:_on_data(pipe, chunk)
  self.buffer = self.buffer .. chunk
  while true do
    local newline = string.find(self.buffer, "\n", 1, true)
    if not newline then
      break
    end
    local raw = string.sub(self.buffer, 1, newline - 1)
    self.buffer = string.sub(self.buffer, newline + 1)
    local frame = util.trim(raw)
    if #raw > MAX_FRAME_BYTES or #frame > MAX_FRAME_BYTES then
      self:_log("Dropping connection: server frame exceeded the 8 MiB limit")
      self:_abort_connection(pipe, "Server frame exceeded the frame limit; reconnecting")
      return
    end
    if #frame > 0 then
      self:_handle_frame(frame)
      if self.pipe ~= pipe then
        return
      end
    end
  end
  if #self.buffer > MAX_FRAME_BYTES then
    self:_log("Dropping connection: unterminated server frame exceeded the 8 MiB limit")
    self:_abort_connection(pipe, "Server frame exceeded the frame limit; reconnecting")
  end
end

function Client:_handle_frame(frame)
  local decode_ok, message = pcall(vim.json.decode, frame)
  if not decode_ok then
    self:_log("Ignoring malformed server frame")
    return
  end
  if type(message) ~= "table" then
    self:_log("Ignoring non-object server frame")
    return
  end

  local has_id = message.id ~= nil and message.id ~= vim.NIL
  if has_id then
    local entry = self.pending[message.id]
    if not entry then
      return
    end
    self.pending[message.id] = nil
    util.close_timer(entry.timer)
    entry.timer = nil
    local callback = entry.callback
    if message.error ~= nil and message.error ~= vim.NIL then
      if callback then
        callback(parse_rpc_error(message.error), nil)
      end
    else
      local result = message.result
      if result == vim.NIL then
        result = nil
      end
      if callback then
        callback(nil, result)
      end
    end
    return
  end

  if message.error ~= nil and message.error ~= vim.NIL then
    local err = parse_rpc_error(message.error)
    self:_log(
      string.format(
        "Server returned an error without a request id: %s (%s)",
        tostring(err.rpc_message),
        tostring(err.code)
      )
    )
    return
  end

  local method = message.method
  if method == "project/updated" then
    self:_log("Desktop updated project analysis")
  elseif method == "projects/changed" then
    self:_log("Desktop project list changed")
  else
    self:_log("Ignoring unknown server notification: " .. tostring(method))
  end
end

function Client:_start_ping()
  self:_clear_ping()
  local timer = uv.new_timer()
  self.ping_timer = timer
  timer:start(self.ping_interval_ms, self.ping_interval_ms, function()
    vim.schedule(function()
      if self.ping_timer ~= timer then
        return
      end
      local pipe = self.pipe
      if not pipe or not self:is_connected() then
        return
      end
      self:request("ping", empty_object(), function(err)
        if self.pipe ~= pipe or self.stopped then
          return
        end
        if err then
          self:_log("Heartbeat failed: " .. util.error_message(err))
          self:_abort_connection(pipe, "Heartbeat failed; reconnecting")
        end
      end, self.ping_timeout_ms)
    end)
  end)
end

function Client:_clear_ping()
  local timer = self.ping_timer
  self.ping_timer = nil
  util.close_timer(timer)
end

Client.PROTOCOL_VERSION = M.PROTOCOL_VERSION
Client.SUPPORTED_PROTOCOL_VERSIONS = M.SUPPORTED_PROTOCOL_VERSIONS
Client.describe_capabilities = describe_capabilities

return Client
