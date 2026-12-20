local tests_dir = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h")
package.path = tests_dir .. "/?.lua;" .. package.path
vim.opt.runtimepath:prepend(vim.fn.fnamemodify(tests_dir, ":h"))
local helpers = require("helpers")
local activity = require("developaa.collectors.activity")
local diagnostics = require("developaa.collectors.diagnostics")
local git = require("developaa.collectors.git")
local util = require("developaa.util")
local workspace = require("developaa.workspace")

helpers.run(function()
  local root = assert(os.getenv("DEVELOPAA_TEST_ROOT"), "missing DEVELOPAA_TEST_ROOT")
  local expected_workspace_id = assert(
    os.getenv("DEVELOPAA_EXPECTED_WSID"),
    "missing DEVELOPAA_EXPECTED_WSID"
  )

  helpers.assert_eq(
    util.sha1_hex("abc"),
    "a9993e364706816aba3e25717850c26c9cd0d89d",
    "SHA-1 vector abc"
  )
  helpers.assert_eq(
    util.sha1_hex(""),
    "da39a3ee5e6b4b0d3255bfef95601890afd80709",
    "SHA-1 vector empty"
  )
  helpers.assert_eq(
    util.workspace_id_for(root),
    expected_workspace_id,
    "workspace ID matches Rust/Node normalization"
  )
  if util.is_windows then
    helpers.assert_eq(
      util.relative_path("C:\\", "C:\\src\\app.ts"),
      "src/app.ts",
      "relative path from drive root"
    )
    helpers.assert_eq(util.relative_path("C:\\", "C:\\"), nil, "drive root has no relative path")
  else
    helpers.assert_eq(util.relative_path("/", "/src/app.ts"), "src/app.ts", "relative path from filesystem root")
    helpers.assert_eq(util.relative_path("/", "/"), nil, "filesystem root has no relative path")
  end

  local metadata = workspace.detect_metadata(root)
  helpers.assert_eq(metadata.language, "TypeScript", "detected language")
  helpers.assert_eq(metadata.framework, "React", "detected framework")

  local context = workspace.context(nil, root)
  helpers.assert_eq(context.root, util.display_path(root), "workspace root")
  helpers.assert_eq(context.id, expected_workspace_id, "workspace context id")
  helpers.assert_eq(context.language, "TypeScript", "workspace context language")
  helpers.assert_eq(context.framework, "React", "workspace context framework")

  -- Diagnostics: only metadata for buffers inside the workspace, sorted and
  -- capped; source contents are never read or included.
  local source_file = workspace.join(root, "src")
  source_file = workspace.join(source_file, "app.ts")
  vim.cmd("edit " .. vim.fn.fnameescape(source_file))
  local bufnr = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_lines(bufnr, 0, -1, false, { "const secretSource = 'do-not-send';" })
  vim.bo[bufnr].filetype = "typescript"
  local namespace = vim.api.nvim_create_namespace("developaa-test")
  vim.diagnostic.set(namespace, bufnr, {
    {
      lnum = 0,
      col = 4,
      severity = vim.diagnostic.severity.ERROR,
      message = "  Type mismatch  ",
      code = "TS2322",
      source = "typescript",
    },
    {
      lnum = 2,
      col = 1,
      severity = vim.diagnostic.severity.WARN,
      message = "Unused variable",
      code = 7,
      source = "lua_ls",
    },
    {
      lnum = 1,
      col = 0,
      severity = vim.diagnostic.severity.INFO,
      message = "Info message",
    },
    {
      lnum = 1,
      col = 0,
      severity = vim.diagnostic.severity.HINT,
      message = "Hint message",
    },
    {
      lnum = 0,
      col = 0,
      severity = vim.diagnostic.severity.ERROR,
      message = "   ",
    },
  })

  local outside = os.getenv("DEVELOPAA_OUTSIDE_FILE")
  if outside and #outside > 0 then
    vim.cmd("edit " .. vim.fn.fnameescape(outside))
    local outside_buf = vim.api.nvim_get_current_buf()
    vim.diagnostic.set(namespace, outside_buf, {
      { lnum = 0, col = 0, severity = vim.diagnostic.severity.ERROR, message = "Outside" },
    })
  end
  vim.api.nvim_set_current_buf(bufnr)

  local collected = diagnostics.collect(root, 10)
  helpers.assert_eq(#collected, 4, "diagnostic count excludes empty message and outside file")
  helpers.assert_eq(collected[1].severity, "error", "first diagnostic severity")
  helpers.assert_eq(collected[1].file, "src/app.ts", "diagnostic relative path")
  helpers.assert_eq(collected[1].line, 1, "diagnostic line is 1-based")
  helpers.assert_eq(collected[1].column, 5, "diagnostic column is 1-based")
  helpers.assert_eq(collected[1].message, "Type mismatch", "diagnostic message trimmed")
  helpers.assert_eq(collected[1].code, "TS2322", "diagnostic code")
  helpers.assert_eq(collected[1].source, "typescript", "diagnostic source")
  helpers.assert_eq(collected[2].severity, "warning", "warning ordering")
  helpers.assert_eq(collected[2].code, "7", "numeric code stringified")
  helpers.assert_eq(collected[3].severity, "information", "info severity mapping")
  helpers.assert_eq(collected[4].severity, "hint", "hint severity mapping")

  local encoded = vim.json.encode(collected)
  helpers.assert_true(
    not string.find(encoded, "do-not-send", 1, true),
    "diagnostic payload must not contain source contents"
  )
  helpers.assert_eq(#diagnostics.collect(root, 2), 2, "diagnostic cap is enforced")
  helpers.assert_eq(#diagnostics.collect(root, 50000), 4, "diagnostic cap clamps without expanding")

  vim.diagnostic.set(namespace, bufnr, {
    {
      lnum = 0,
      col = 0,
      severity = vim.diagnostic.severity.ERROR,
      message = string.rep("m", 3000),
      code = string.rep("c", 500),
      source = string.rep("s", 500),
    },
  })
  local clamped = diagnostics.collect(root, 10)
  helpers.assert_eq(#clamped[1].message, 2000, "message clamp")
  helpers.assert_eq(#clamped[1].code, 200, "code clamp")
  helpers.assert_eq(#clamped[1].source, 200, "source clamp")

  -- Activity metadata.
  local active = activity.collect(root, bufnr)
  helpers.assert_eq(active.activeFile, "src/app.ts", "active file relative path")
  helpers.assert_eq(active.languageId, "typescript", "active file language")
  helpers.assert_true(type(active.updatedAt) == "string" and #active.updatedAt > 0, "activity timestamp")

  if outside and #outside > 0 then
    vim.cmd("edit " .. vim.fn.fnameescape(outside))
    local outside_activity = activity.collect(root, vim.api.nvim_get_current_buf())
    helpers.assert_eq(outside_activity.activeFile, nil, "outside active file omitted")
    helpers.assert_eq(outside_activity.languageId, nil, "outside language omitted")
    helpers.assert_true(type(outside_activity.updatedAt) == "string", "outside activity timestamp")
  end

  -- Git porcelain v2 parser metadata and caps.
  local sample = table.concat({
    "# branch.head feature/demo",
    "# branch.upstream origin/feature/demo",
    "# branch.ab +2 -1",
    "1 .M N... 100644 100644 100644 abcdef abcdef src/modified file.ts",
    "1 A. N... 000000 100644 100644 abcdef abcdef src/staged.ts",
    "2 R. N... 100644 100644 100644 abcdef abcdef R100 src/new name.ts\tsrc/old name.ts",
    "u UU N... 100644 100644 100644 100644 abcdef abcdef abcdef src/conflict.ts",
    "? untracked.txt",
    "",
  }, "\n")
  local parsed = git.parse_git_status(sample, "2026-01-01T00:00:00Z")
  helpers.assert_eq(parsed.isRepository, true, "git isRepository")
  helpers.assert_eq(parsed.branch, "feature/demo", "git branch")
  helpers.assert_eq(parsed.upstream, "origin/feature/demo", "git upstream")
  helpers.assert_eq(parsed.ahead, 2, "git ahead")
  helpers.assert_eq(parsed.behind, 1, "git behind")
  helpers.assert_eq(parsed.staged, 3, "git staged count")
  helpers.assert_eq(parsed.modified, 2, "git modified count includes conflict")
  helpers.assert_eq(parsed.renamed, 1, "git renamed count")
  helpers.assert_eq(parsed.untracked, 1, "git untracked count")
  helpers.assert_eq(parsed.changedFiles[1], "src/modified file.ts", "git path with spaces")
  helpers.assert_eq(parsed.changedFiles[3], "src/new name.ts", "git rename new path")
  helpers.assert_eq(parsed.changedFiles[4], "src/conflict.ts", "git conflict path")

  local many = { "# branch.head main" }
  for index = 1, 205 do
    table.insert(many, string.format("? file-%03d.txt", index))
  end
  local capped = git.parse_git_status(table.concat(many, "\n"), "2026-01-01T00:00:00Z")
  helpers.assert_eq(capped.untracked, 205, "untracked count is not capped")
  helpers.assert_eq(#capped.changedFiles, 200, "changed file cap is 200")
  helpers.assert_eq(capped.branch, "main", "branch parsed")

  local non_repo_status
  git.collect(root, function(status)
    non_repo_status = status
  end)
  helpers.assert_eq(non_repo_status, nil, "git collection is asynchronous")
  helpers.assert_true(
    vim.wait(5000, function()
      return non_repo_status ~= nil
    end, 20),
    "git collection completed"
  )
  helpers.assert_eq(non_repo_status.isRepository, false, "non-repository status")
  helpers.assert_eq(#non_repo_status.changedFiles, 0, "empty changed files array")

  local json_status = vim.json.encode(non_repo_status)
  helpers.assert_true(
    json_status:find('"changedFiles":[]', 1, true) ~= nil,
    "empty changedFiles encodes as an array"
  )
end)
