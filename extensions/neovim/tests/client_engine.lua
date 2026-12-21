local tests_dir = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h")
package.path = tests_dir .. "/?.lua;" .. package.path
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(tests_dir, ":h"))
local helpers = require("helpers")
local Client = require("developaa.client")
local runtime = require("developaa.runtime")

helpers.run(function()
  local runtime_file = assert(arg[1], "missing runtime file argument")
  local project_dir = assert(arg[2], "missing project directory argument")
  local expected_server_version = assert(arg[3], "missing server version argument")
  local secret_token = assert(runtime.read(runtime_file), "runtime file missing").token

  local statuses = {}
  local logs = {}
  local client = Client.new({
    log = function(line)
      table.insert(logs, line)
    end,
    on_status = function(status)
      table.insert(statuses, status)
    end,
    runtime_file = runtime_file,
    handshake_timeout_ms = 5000,
    request_timeout_ms = 5000,
    ping_interval_ms = 60000,
    ping_timeout_ms = 2000,
    retry_base_ms = 100,
    retry_max_ms = 400,
  })

  local ok, err = xpcall(function()
    client:start()
    helpers.wait_connected(client, statuses, logs, 5000)
    helpers.assert_eq(client:negotiated_protocol(), "1.0", "negotiated protocol")
    helpers.assert_eq(
      client:connected_server_version(),
      expected_server_version,
      "server version"
    )
    local connection_id = client:connection_id()
    helpers.assert_true(
      type(connection_id) == "string" and #connection_id > 0,
      "connection id is present"
    )

    local capabilities = client:server_capabilities()
    helpers.assert_eq(capabilities.diagnostics, true, "diagnostics capability")
    helpers.assert_eq(capabilities.git, true, "git capability")
    helpers.assert_eq(capabilities.activity, true, "activity capability")
    for _, method in ipairs({
      "workspace/register",
      "workspace/unregister",
      "diagnostics/publish",
      "git/publish",
      "activity/publish",
    }) do
      local found = false
      for _, advertised in ipairs(capabilities.supportedMethods) do
        if advertised == method then
          found = true
          break
        end
      end
      helpers.assert_true(found, "advertised method " .. method)
    end
    helpers.assert_true(capabilities.rateLimit ~= nil, "rateLimit advertised")
    helpers.assert_true(capabilities.rateLimit.burst >= 1, "rateLimit burst")

    local handshake_log = false
    for _, line in ipairs(logs) do
      if string.find(line, "Handshake complete (protocol 1.0, server", 1, true) then
        handshake_log = true
      end
    end
    helpers.assert_true(handshake_log, "handshake completion log")

    local ping_err, pong = helpers.request(client, "ping")
    helpers.assert_eq(ping_err, nil, "ping error")
    helpers.assert_eq(pong.version, expected_server_version, "ping server version")

    local register_err, project = helpers.request(client, "workspace/register", {
      workspaceId = "legacy-neovim-conformance",
      path = project_dir,
      ide = { name = "Neovim Conformance", version = "0.1.0" },
      language = "TypeScript",
      framework = "React",
    })
    helpers.assert_eq(register_err, nil, "register error")
    helpers.assert_eq(#project.id, 23, "workspace id length")
    helpers.assert_match(project.id, "^ws%-%x+$", "workspace id shape")

    local diag_err, snapshot = helpers.request(client, "diagnostics/publish", {
      workspaceId = project.id,
      diagnostics = {
        {
          file = "src/index.ts",
          severity = "error",
          code = "TS1005",
          source = "typescript",
          message = "Expected ';'.",
          line = 1,
          column = 1,
        },
      },
    })
    helpers.assert_eq(diag_err, nil, "diagnostics publish error")
    helpers.assert_eq(snapshot.analysis.errors, 1, "published error count")

    local fetch_err, fetched = helpers.request(client, "project/get", {
      workspaceId = project.id,
    })
    helpers.assert_eq(fetch_err, nil, "project get error")
    helpers.assert_eq(#fetched.diagnostics, 1, "fetched diagnostics count")
    helpers.assert_eq(fetched.diagnostics[1].file, "src/index.ts", "fetched diagnostic path")

    local missing_err = select(1, helpers.request(client, "project/get", {
      workspaceId = "ws-missing",
    }))
    helpers.assert_true(type(missing_err) == "table", "structured RPC error table")
    helpers.assert_eq(missing_err.code, -32004, "not_found code")
    helpers.assert_eq(missing_err.kind, "not_found", "not_found kind")
    helpers.assert_eq(missing_err.retryable, false, "not_found retryable")

    local unsupported_err = select(1, helpers.request(client, "desktop/source/read", {}))
    helpers.assert_true(type(unsupported_err) == "string", "unsupported method error")
    helpers.assert_true(
      string.find(unsupported_err, "does not support method: desktop/source/read", 1, true) ~= nil,
      "unsupported method actionable message"
    )

    local unregister_err = helpers.request(client, "workspace/unregister", {
      workspaceId = project.id,
    })
    helpers.assert_eq(unregister_err, nil, "unregister error")
    local list_err, projects = helpers.request(client, "project/list", vim.empty_dict())
    helpers.assert_eq(list_err, nil, "project list error")
    helpers.assert_eq(#projects, 0, "project list empty")

    client:stop()
    helpers.assert_true(
      helpers.find_status(statuses, function(status)
        return status.state == "disabled"
      end) ~= nil,
      "disabled status after stop"
    )
  end, function(message)
    return tostring(message) .. "\n" .. helpers.status_text(statuses, logs)
  end)

  client:stop()
  if not ok then
    error(err)
  end

  local serialized_statuses = vim.json.encode(statuses)
  local all_logs = table.concat(logs, "\n")
  helpers.assert_true(
    string.find(all_logs, secret_token, 1, true) == nil,
    "runtime token must not appear in logs"
  )
  helpers.assert_true(
    string.find(serialized_statuses, secret_token, 1, true) == nil,
    "runtime token must not appear in status"
  )
end)
