local tests_dir = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h")
package.path = tests_dir .. "/?.lua;" .. package.path
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(tests_dir, ":h"))
local helpers = require("helpers")
local workspace = require("developaa.workspace")

helpers.run(function()
  local runtime_file = assert(arg[1], "missing runtime file argument")
  local root = assert(arg[2], "missing project directory argument")
  local result_file = assert(arg[3], "missing result file argument")
  local expected_workspace_id = assert(arg[4], "missing expected workspace id")

  local source_file = workspace.join(workspace.join(root, "src"), "app.ts")
  vim.cmd("edit " .. vim.fn.fnameescape(source_file))
  local bufnr = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_lines(bufnr, 0, -1, false, {
    "const secretSourceContents = 'never-transmit-this';",
  })
  vim.bo[bufnr].filetype = "typescript"
  local namespace = vim.api.nvim_create_namespace("developaa-service-test")
  vim.diagnostic.set(namespace, bufnr, {
    {
      lnum = 0,
      col = 0,
      severity = vim.diagnostic.severity.ERROR,
      message = "Type mismatch in service test",
      code = "TS2322",
      source = "typescript",
    },
  })

  local developaa = require("developaa")
  developaa.setup({
    enabled = true,
    auto_connect = true,
    runtime_file = runtime_file,
    root_dir = root,
    capture_diagnostics = true,
    capture_git = true,
    capture_activity = true,
    max_diagnostics = 100,
    diagnostics_debounce_ms = 100,
    git_debounce_ms = 100,
    activity_debounce_ms = 50,
  })

  local function logs_text()
    return table.concat(developaa.log_lines(), "\n")
  end

  local published = vim.wait(6000, function()
    local snapshot = developaa.status()
    local logs = logs_text()
    return snapshot.connected
      and snapshot.workspace ~= nil
      and snapshot.workspace.id == expected_workspace_id
      and string.find(logs, "Published 1 diagnostics", 1, true) ~= nil
      and string.find(logs, "Published non%-repository git status") ~= nil
  end, 25)
  if not published then
    error("Connector service did not publish initial state:\n" .. logs_text())
  end

  -- Wait briefly for the queued activity notification to be written.
  helpers.sleep(150)
  local connected_snapshot = developaa.status()
  local status_text = developaa.show_status()
  local log_text = logs_text()

  developaa.stop()
  local stopped_snapshot = developaa.status()
  helpers.assert_eq(stopped_snapshot.state, "disabled", "service disabled after stop")
  helpers.assert_eq(stopped_snapshot.connected, false, "service disconnected after stop")
  helpers.sleep(400)

  local token = require("developaa.runtime").read(runtime_file).token
  helpers.assert_true(
    string.find(log_text, token, 1, true) == nil,
    "runtime token must not appear in service log"
  )
  helpers.assert_true(
    string.find(status_text, token, 1, true) == nil,
    "runtime token must not appear in status text"
  )
  helpers.assert_true(
    string.find(vim.json.encode(connected_snapshot), token, 1, true) == nil,
    "runtime token must not appear in status snapshot"
  )

  helpers.write_result(result_file, {
    ok = true,
    connected = connected_snapshot,
    stopped = stopped_snapshot,
    status_text = status_text,
    logs = developaa.log_lines(),
  })
end)
