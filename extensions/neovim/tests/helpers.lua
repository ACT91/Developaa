local M = {}

function M.assert_true(value, label)
  if not value then
    error((label or "assertion failed") .. ": expected truthy value", 2)
  end
end

function M.assert_eq(actual, expected, label)
  if actual ~= expected then
    error(
      string.format(
        "%s: expected %s, got %s",
        label or "assertion failed",
        vim.inspect(expected),
        vim.inspect(actual)
      ),
      2
    )
  end
end

function M.assert_match(value, pattern, label)
  if type(value) ~= "string" or not string.match(value, pattern) then
    error(
      string.format(
        "%s: %s did not match pattern %s",
        label or "assertion failed",
        vim.inspect(value),
        vim.inspect(pattern)
      ),
      2
    )
  end
end

function M.sleep(ms)
  vim.wait(ms, function()
    return false
  end, 20)
end

function M.request(client, method, params, timeout_ms)
  timeout_ms = timeout_ms or 5000
  local done = false
  local result = nil
  local err = nil
  client:request(method, params or vim.empty_dict(), function(callback_err, callback_result)
    err = callback_err
    result = callback_result
    done = true
  end, timeout_ms)
  if not done then
    local ok = vim.wait(timeout_ms + 1500, function()
      return done
    end, 10)
    if not ok then
      error("Timed out waiting for request: " .. tostring(method))
    end
  end
  return err, result
end

function M.write_result(path, value)
  local handle = assert(io.open(path, "w"))
  handle:write(vim.json.encode(value))
  handle:close()
end

function M.status_text(statuses, logs)
  local lines = {}
  for index, status in ipairs(statuses) do
    table.insert(
      lines,
      string.format(
        "status[%d]=%s:%s",
        index,
        tostring(status.state),
        tostring(status.detail)
      )
    )
  end
  for index, line in ipairs(logs or {}) do
    table.insert(lines, string.format("log[%d]=%s", index, tostring(line)))
  end
  return table.concat(lines, "\n")
end

function M.find_status(statuses, predicate)
  for _, status in ipairs(statuses) do
    if predicate(status) then
      return status
    end
  end
  return nil
end

function M.wait_connected(client, statuses, logs, timeout_ms)
  local ok = vim.wait(timeout_ms or 5000, function()
    return client:is_connected()
      and M.find_status(statuses, function(status)
        return status.state == "connected"
      end) ~= nil
  end, 20)
  if not ok then
    io.stderr:write(M.status_text(statuses, logs) .. "\n")
    error("Timed out waiting for connection")
  end
end

function M.wait_status(statuses, predicate, timeout_ms, label)
  local found = vim.wait(timeout_ms or 4000, function()
    return M.find_status(statuses, predicate) ~= nil
  end, 20)
  if not found then
    error("Timed out waiting for status: " .. tostring(label))
  end
  return M.find_status(statuses, predicate)
end

function M.run(main)
  local ok, err = xpcall(main, function(message)
    return tostring(message) .. "\n" .. debug.traceback()
  end)
  if not ok then
    io.stderr:write("FAIL: " .. tostring(err) .. "\n")
    io.stderr:flush()
    os.exit(1)
  end
end

return M
