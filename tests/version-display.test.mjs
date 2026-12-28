import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  ".."
);

async function read(relativePath) {
  return readFile(path.join(repoRoot, relativePath), "utf8");
}

test("all release metadata components use the same version", () => {
  const result = spawnSync(
    process.execPath,
    [path.join(repoRoot, "scripts", "verify-release-version.mjs")],
    { cwd: repoRoot, encoding: "utf8" }
  );
  assert.equal(
    result.status,
    0,
    `verify-release-version.mjs failed:\n${result.stdout}\n${result.stderr}`
  );
  assert.match(result.stdout, /All release components use version \d+\.\d+\.\d+/);
});

test("Settings shows the runtime app version without a hardcoded version literal", async () => {
  const source = await read("apps/desktop/src/views/SettingsView.tsx");
  assert.doesNotMatch(
    source,
    /["'`]\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?["'`]/,
    "SettingsView must not hardcode a semantic version"
  );
  assert.match(source, /appInfo\?\.version/);
  assert.match(source, /label="Release channel"/);
  assert.match(source, /platformLabel\(appInfo\.platform\)/);
  assert.match(source, /Preview - unsigned|capitalize\(appInfo\.channel\)/);
});

test("desktop app info comes from the packaged app and keeps its channel labels", async () => {
  const libSource = await read("apps/desktop/src-tauri/src/lib.rs");
  const updateSource = await read("apps/desktop/src-tauri/src/update.rs");
  assert.match(libSource, /app\.package_info\(\)\.version\.to_string\(\)/);
  assert.match(libSource, /struct AppInfo \{/);
  assert.match(libSource, /channel: update::RELEASE_CHANNEL\.to_string\(\)/);
  assert.match(libSource, /signing_status: update::SIGNING_STATUS\.to_string\(\)/);
  assert.match(
    updateSource,
    /pub\(crate\) const RELEASE_CHANNEL: &str = "preview";/
  );
  assert.match(
    updateSource,
    /pub\(crate\) const SIGNING_STATUS: &str = "unsigned";/
  );
});

test("update commands are registered and exposed through the desktop API", async () => {
  const libSource = await read("apps/desktop/src-tauri/src/lib.rs");
  const apiSource = await read("apps/desktop/src/lib/api.ts");
  const handlerStart = libSource.indexOf("tauri::generate_handler![");
  const handlerEnd = libSource.indexOf("])", handlerStart);
  assert.ok(handlerStart >= 0 && handlerEnd > handlerStart);
  const handlerBlock = libSource.slice(handlerStart, handlerEnd);
  for (const command of [
    "get_app_info",
    "get_update_state",
    "check_for_updates",
    "download_update",
    "reveal_downloaded_update",
    "open_release_link",
  ]) {
    assert.ok(
      handlerBlock.includes(command),
      `${command} should be registered in lib.rs`
    );
    assert.ok(
      apiSource.includes(`"${command}"`),
      `${command} should be invoked from api.ts`
    );
  }
  assert.match(apiSource, /getAppInfo\(\): Promise<AppInfo>/);
  assert.match(apiSource, /checkForUpdates\(\): Promise<UpdateCheckOutcome>/);
});
