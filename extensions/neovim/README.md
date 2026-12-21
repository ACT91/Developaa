# Developaa — Neovim connector

Connects Neovim to the Developaa desktop app or headless `developaa-daemon`.
The connector is a metadata-only local IPC client: it registers the workspace
and publishes diagnostics, read-only git status, and active-file identity over
the authenticated named pipe or Unix socket. It never sends source file
contents, diffs, terminal output, `.env` files, clipboard data, or credentials.

Requires Neovim 0.10 or newer (tested with 0.13.0 on Windows; the protocol code
uses `vim.uv`, `vim.json`, `vim.fs`, `vim.system`, and `vim.diagnostic`). No
network access, account, or external Lua plug-in is required.

## Install

Copy or clone this directory (`extensions/neovim`) somewhere on Neovim's
`runtimepath`, or install it with your plug-in manager. For example, with a
local checkout:

```lua
-- init.lua (lazy.nvim)
{
  dir = "C:/path/to/Developaa/extensions/neovim",
  name = "developaa",
  lazy = false,
  config = function()
    require("developaa").setup()
  end,
}
```

Native package layout:

```text
<data-dir>/site/pack/vendor/start/developaa/
  lua/developaa/...
  plugin/developaa.lua
```

When loaded as a normal start package, `plugin/developaa.lua` calls
`require("developaa").setup()` with defaults. Set `vim.g.developaa_auto_setup =
false` before startup if you prefer to call `setup()` yourself (for example in
a lazy.nvim `config` function).

## Configuration

All settings are optional:

```lua
require("developaa").setup({
  enabled = true,
  auto_connect = true,
  runtime_file = "",       -- custom runtime.json; empty uses the platform default
  root_dir = "",           -- custom workspace root; empty detects project root
  capture_diagnostics = true,
  capture_git = true,
  capture_activity = true,
  max_diagnostics = 2000,  -- clamped to 100..5000
  diagnostics_debounce_ms = 700,
  git_debounce_ms = 1500,
  activity_debounce_ms = 350,
})
```

`runtime_file` defaults to:

- Windows: `%LOCALAPPDATA%\Developaa\runtime.json`
- Unix: `$XDG_RUNTIME_DIR/developaa/runtime.json` (documented fallbacks apply)

`root_dir` defaults to the nearest project marker (`.git`, `package.json`,
`Cargo.toml`, `pyproject.toml`, `go.mod`, `pom.xml`, `build.gradle`,
`build.gradle.kts`, `composer.json`, `Gemfile`) for the current buffer, then
the working directory. Workspace IDs match the Rust engine and the VS Code
connector (`ws-` plus the first 20 hex characters of SHA-1 over the normalized
path).

## Commands

- `:DevelopaaReconnect` — reconnect to the desktop app
- `:DevelopaaStatus` — show connection, protocol, capabilities, and privacy state
- `:DevelopaaLog` — open the local connector log in a scratch split
- `:DevelopaaStop` / `:DevelopaaStart` — disconnect or reconnect the connector

Lua API: `require("developaa").status()`, `.show_status()`, `.reconnect()`,
`.stop()`, `.start()`, and `.setup(options)`.

## What is sent

- Workspace metadata: normalized root path, detected language/framework, and
  Neovim version.
- Diagnostics for open buffers inside the workspace root: relative file path,
  severity, message, line, column, optional rule code and source.
- Git metadata: repository flag, branch, upstream, ahead/behind counts,
  staged/modified/untracked/deleted/renamed counts, and up to 200 changed paths.
- Active buffer metadata: workspace-relative file path, filetype, timestamp.

## What is never sent

Source file contents, full buffer text, diffs, terminal output, `.env` files,
clipboard contents, secrets, or credentials. The connector does not crawl the
source tree. It only inspects project manifest metadata and Neovim's diagnostic
and buffer metadata. The runtime token is read from `runtime.json` and used only
for the `initialize` handshake; it is never logged, printed, or persisted by the
connector.

Git state is collected with one fixed, read-only command
(`git --no-optional-locks -C <root> status --porcelain=v2 --branch
--untracked-files=normal`) without a shell, with an 8-second timeout and a
bounded output cap. The connector does not run arbitrary processes, stage or
commit, or modify project files; `--no-optional-locks` prevents optional index
locks. If git is unavailable or the folder is not a repository, a non-repository
status is published.

## Protocol behavior

- Local named pipe / Unix domain socket only; newline-delimited JSON-RPC 2.0.
- `initialize` first, with `protocolVersion` `"1.0"` and
  `supportedProtocolVersions`, an 8-second handshake deadline, and validation of
  capabilities (`diagnostics`, `git`, `activity`, required methods).
- Checks advertised `supportedMethods` before requests or notifications.
- Preserves structured errors (`code`, `kind`, `retryable`, `retryAfterMs`,
  `supportedVersions`) and reports version mismatches with an actionable message.
- Retries `rate_limited` requests at most twice using clamped `retryAfterMs`
  (10 ms–5 s) and logs each retry.
- Bounds outgoing frames and queued bytes at 8 MiB, rejects inbound frames over
  8 MiB, and reconnects with 2 s–10 s exponential backoff after handshake,
  heartbeat, or socket failures. After reconnecting it re-registers and
  republishes diagnostics, git state, and activity.
- Sends a `ping` heartbeat every 30 seconds (5-second timeout).
- `stop()`/deactivation clears timers, closes the socket, rejects pending work,
  and publishes no further events.

## Troubleshooting

1. Start the Developaa desktop app or headless daemon.
2. Run `:DevelopaaStatus` and check the runtime file path.
3. Make sure the desktop wrote `runtime.json` in the platform location above.
4. Run `:DevelopaaReconnect` and inspect `:DevelopaaLog`.
5. For a custom runtime file, set `runtime_file` in `setup()`.

## Privacy

All data stays on this machine. The engine endpoint is a local named pipe or
Unix domain socket authenticated with a per-run token. The connector sends
metadata only and never sends source contents. See the repository's
`docs/security/privacy.md` and `docs/protocol/connectors.md`.
