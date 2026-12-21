local tests_dir = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h")
package.path = tests_dir .. "/?.lua;" .. package.path
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(tests_dir, ":h"))
local helpers = require("helpers")
local Client = require("developaa.client")

helpers.run(function()
  local scenario = assert(arg[1], "missing scenario argument")
  local runtime_file = assert(arg[2], "missing runtime file argument")
  local result_file = assert(arg[3], "missing result file argument")

  local statuses = {}
  local logs = {}
  local options = {
    log = function(line)
      table.insert(logs, line)
    end,
    on_status = function(status)
      table.insert(statuses, status)
    end,
    runtime_file = runtime_file,
    handshake_timeout_ms = 1000,
    request_timeout_ms = 2000,
    ping_interval_ms = 60000,
    ping_timeout_ms = 1000,
    retry_base_ms = 60,
    retry_max_ms = 120,
  }

  if scenario == "handshake_timeout" then
    options.handshake_timeout_ms = 120
    options.retry_base_ms = 50
    options.retry_max_ms = 100
  elseif scenario == "heartbeat_timeout" then
    options.ping_interval_ms = 70
    options.ping_timeout_ms = 70
    options.retry_base_ms = 50
    options.retry_max_ms = 100
  elseif scenario == "oversized_outgoing" or scenario == "oversized_inbound" then
    options.retry_base_ms = 50
    options.retry_max_ms = 100
  end

  local client = Client.new(options)
  local result = {}

  local ok, err = xpcall(function()
    if scenario == "rate_limit_retry" then
      client:start()
      helpers.wait_connected(client, statuses, logs, 3000)
      local request_err, pong = helpers.request(client, "ping", vim.empty_dict(), 3000)
      helpers.assert_eq(request_err, nil, "rate-limited request eventually succeeds")
      helpers.assert_eq(pong.version, "0.1.0", "pong version")
      local retry_logged = false
      for _, line in ipairs(logs) do
        if string.find(line, "Rate limited on ping; retrying in 25 ms (retry 1/2)", 1, true) then
          retry_logged = true
        end
      end
      helpers.assert_true(retry_logged, "rate limit retry log")
      result = { ok = true }
    elseif scenario == "rate_limit_cap" then
      client:start()
      helpers.wait_connected(client, statuses, logs, 3000)
      local request_err = select(1, helpers.request(client, "ping", vim.empty_dict(), 3000))
      helpers.assert_true(type(request_err) == "table", "structured rate-limit error")
      helpers.assert_eq(request_err.code, -32006, "rate limit code")
      helpers.assert_eq(request_err.kind, "rate_limited", "rate limit kind")
      helpers.assert_eq(request_err.retryable, true, "rate limit retryable")
      helpers.assert_eq(request_err.retryAfterMs, 5, "rate limit retryAfterMs")
      helpers.assert_eq(client:is_connected(), true, "connection stays open")
      local retries = 0
      local second_logged = false
      for _, line in ipairs(logs) do
        if string.find(line, "Rate limited on ping", 1, true) then
          retries = retries + 1
        end
        if string.find(line, "(retry 2/2)", 1, true) then
          second_logged = true
        end
      end
      helpers.assert_eq(retries, 2, "bounded retry count")
      helpers.assert_true(second_logged, "second retry logged")
      result = { ok = true }
    elseif scenario == "version_mismatch" then
      client:start()
      local status = helpers.wait_status(statuses, function(candidate)
        return candidate.state == "error"
      end, 3000, "actionable handshake error")
      helpers.assert_true(
        string.find(status.detail, "incompatible protocol version", 1, true) ~= nil,
        "version mismatch message"
      )
      helpers.assert_true(
        string.find(status.detail, "engine supports 2.0", 1, true) ~= nil,
        "engine supported versions in error"
      )
      helpers.assert_true(
        string.find(status.detail, "connector supports 1.0", 1, true) ~= nil,
        "connector supported versions in error"
      )
      helpers.assert_eq(client:is_connected(), false, "not connected after rejection")
      helpers.sleep(300)
      result = { ok = true, detail = status.detail }
    elseif scenario == "handshake_timeout" then
      client:start()
      local status = helpers.wait_status(statuses, function(candidate)
        return candidate.state == "error" and candidate.detail == "Handshake timed out"
      end, 3000, "handshake timeout status")
      helpers.assert_true(status ~= nil, "handshake timeout status")
      local timed_out_log = false
      for _, line in ipairs(logs) do
        if line == "Developaa handshake timed out" then
          timed_out_log = true
        end
      end
      helpers.assert_true(timed_out_log, "handshake timeout log")
      helpers.sleep(300)
      result = { ok = true, detail = status.detail }
    elseif scenario == "capabilities_missing" then
      client:start()
      local status = helpers.wait_status(statuses, function(candidate)
        return candidate.state == "error"
      end, 3000, "capability rejection")
      helpers.assert_true(
        string.find(
          status.detail,
          "does not advertise required capabilities: git",
          1,
          true
        ) ~= nil,
        "missing capability detail"
      )
      helpers.assert_eq(client:is_connected(), false, "not connected after capability rejection")
      result = { ok = true, detail = status.detail }
    elseif scenario == "heartbeat_timeout" then
      client:start()
      helpers.wait_connected(client, statuses, logs, 3000)
      local status = helpers.wait_status(statuses, function(candidate)
        return candidate.state == "waiting"
          and string.find(candidate.detail, "Heartbeat failed", 1, true) ~= nil
      end, 3000, "heartbeat failure status")
      helpers.assert_true(status ~= nil, "heartbeat failure status")
      helpers.sleep(300)
      result = { ok = true, detail = status.detail }
    elseif scenario == "oversized_outgoing" then
      client:start()
      helpers.wait_connected(client, statuses, logs, 3000)
      local request_err = select(1, helpers.request(client, "diagnostics/publish", {
        workspaceId = "ws-large",
        diagnostics = {
          {
            file = "src/app.ts",
            severity = "error",
            message = string.rep("x", 9 * 1024 * 1024),
            line = 1,
            column = 1,
          },
        },
      }, 3000))
      helpers.assert_true(type(request_err) == "string", "oversized write rejected")
      local status = helpers.wait_status(statuses, function(candidate)
        return candidate.state == "waiting"
          and string.find(candidate.detail, "Outgoing frame exceeded the frame limit", 1, true) ~= nil
      end, 3000, "oversized outgoing status")
      helpers.assert_true(status ~= nil, "oversized outgoing status")
      helpers.sleep(300)
      result = { ok = true, detail = status.detail }
    elseif scenario == "oversized_inbound" then
      client:start()
      local status = helpers.wait_status(statuses, function(candidate)
        return candidate.state == "waiting"
          and string.find(candidate.detail, "Server frame exceeded the frame limit", 1, true) ~= nil
      end, 3000, "oversized inbound status")
      helpers.assert_true(status ~= nil, "oversized inbound status")
      helpers.sleep(300)
      result = { ok = true, detail = status.detail }
    elseif scenario == "deactivation" then
      client:start()
      helpers.wait_connected(client, statuses, logs, 3000)
      client:stop()
      helpers.assert_true(
        helpers.find_status(statuses, function(candidate)
          return candidate.state == "disabled"
        end) ~= nil,
        "disabled status after stop"
      )
      helpers.sleep(350)
      result = { ok = true }
    else
      error("unknown scenario: " .. tostring(scenario))
    end
  end, function(message)
    return tostring(message) .. "\n" .. helpers.status_text(statuses, logs)
  end)

  client:stop()
  if not ok then
    error(err)
  end

  local token = require("developaa.runtime").read(runtime_file).token
  local serialized_statuses = vim.json.encode(statuses)
  helpers.assert_true(
    string.find(table.concat(logs, "\n"), token, 1, true) == nil,
    "runtime token must not appear in logs"
  )
  helpers.assert_true(
    string.find(serialized_statuses, token, 1, true) == nil,
    "runtime token must not appear in status"
  )

  helpers.write_result(result_file, {
    ok = true,
    scenario = scenario,
    detail = result.detail,
    statuses = statuses,
    logs = logs,
  })
end)
