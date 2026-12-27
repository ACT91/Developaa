import assert from "node:assert/strict";
import { mkdtemp, mkdir, readFile, readdir, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { inflateRawSync } from "node:zlib";

import {
  crc32,
  createVsixBuffer,
  packageVsix,
  renderVsixManifest,
} from "../scripts/package-vscode-extension.mjs";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  ".."
);

async function writeFixtureFile(root, relativePath, contents) {
  const fullPath = path.join(root, ...relativePath.split("/"));
  await mkdir(path.dirname(fullPath), { recursive: true });
  await writeFile(fullPath, contents);
}

async function createExtensionFixture(directory, version) {
  await mkdir(directory, { recursive: true });
  const packageJson = {
    name: "developaa-vscode",
    displayName: "Developaa",
    description: "Fixture connector extension",
    version,
    publisher: "developaa",
    engines: { vscode: "^1.85.0" },
  };
  await writeFixtureFile(
    directory,
    "package.json",
    `${JSON.stringify(packageJson, null, 2)}\n`
  );
  await writeFixtureFile(directory, "README.md", "# Developaa fixture\n");
  await writeFixtureFile(directory, "LICENSE", "MIT\n");
  await writeFixtureFile(directory, "out/extension.js", "exports.activate = () => {};\n");
  await writeFixtureFile(
    directory,
    "out/collectors/git.js",
    "exports.collect = () => ({});\n"
  );
  await writeFixtureFile(directory, "out/extension.js.map", "{\"version\":3}\n");
  return packageJson;
}

function readZipEntries(buffer) {
  let endOffset = -1;
  for (let index = buffer.length - 22; index >= 0; index -= 1) {
    if (buffer.readUInt32LE(index) === 0x06054b50) {
      endOffset = index;
      break;
    }
  }
  assert.notEqual(endOffset, -1, "ZIP end-of-central-directory record exists");
  const entryCount = buffer.readUInt16LE(endOffset + 10);
  const centralOffset = buffer.readUInt32LE(endOffset + 16);
  const entries = new Map();
  let cursor = centralOffset;
  for (let entryIndex = 0; entryIndex < entryCount; entryIndex += 1) {
    assert.equal(buffer.readUInt32LE(cursor), 0x02014b50);
    const method = buffer.readUInt16LE(cursor + 10);
    const expectedCrc = buffer.readUInt32LE(cursor + 16);
    const compressedSize = buffer.readUInt32LE(cursor + 20);
    const uncompressedSize = buffer.readUInt32LE(cursor + 24);
    const nameLength = buffer.readUInt16LE(cursor + 28);
    const extraLength = buffer.readUInt16LE(cursor + 30);
    const commentLength = buffer.readUInt16LE(cursor + 32);
    const localOffset = buffer.readUInt32LE(cursor + 42);
    const name = buffer
      .subarray(cursor + 46, cursor + 46 + nameLength)
      .toString("utf8");

    assert.equal(buffer.readUInt32LE(localOffset), 0x04034b50);
    const localNameLength = buffer.readUInt16LE(localOffset + 26);
    const localExtraLength = buffer.readUInt16LE(localOffset + 28);
    const dataStart =
      localOffset + 30 + localNameLength + localExtraLength;
    const payload = buffer.subarray(dataStart, dataStart + compressedSize);
    const data = method === 8 ? inflateRawSync(payload) : payload;
    assert.equal(data.length, uncompressedSize, `${name} uncompressed size`);
    assert.equal(crc32(data), expectedCrc >>> 0, `${name} CRC32`);
    assert.equal(entries.has(name), false, `duplicate ZIP entry ${name}`);
    entries.set(name, data);
    cursor += 46 + nameLength + extraLength + commentLength;
  }
  return entries;
}

async function listDesktopSourceFiles(directory) {
  const entries = await readdir(directory, { withFileTypes: true });
  const files = [];
  for (const entry of entries) {
    const fullPath = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...(await listDesktopSourceFiles(fullPath)));
    } else if (entry.isFile() && /\.(?:ts|tsx)$/.test(entry.name)) {
      files.push(fullPath);
    }
  }
  return files;
}

test("crc32 matches the standard vector", () => {
  assert.equal(crc32(Buffer.from("123456789", "ascii")), 0xcbf43926);
  assert.equal(crc32(Buffer.alloc(0)), 0);
});

test("manifest derives identity from package metadata and escapes XML", () => {
  const manifest = renderVsixManifest({
    name: "developaa-vscode",
    publisher: "developaa",
    version: "9.8.7",
    displayName: "Developaa & Friends",
    description: "A <safe> connector",
    engines: { vscode: "^1.85.0" },
    extensionKind: ["workspace"],
  });
  assert.match(
    manifest,
    /Id="developaa-vscode" Version="9\.8\.7" Publisher="developaa"/
  );
  assert.match(manifest, /<DisplayName>Developaa &amp; Friends<\/DisplayName>/);
  assert.match(manifest, /A &lt;safe&gt; connector/);
  assert.match(manifest, /Microsoft\.VisualStudio\.Code\.Engine" Value="\^1\.85\.0"/);
  assert.throws(
    () => renderVsixManifest({ name: "developaa-vscode" }),
    /must define name, version, and publisher/
  );
});

test("VSIX buffers are deterministic and contain only expected extension files", () => {
  const pkg = {
    name: "developaa-vscode",
    displayName: "Developaa",
    description: "Fixture connector extension",
    version: "4.5.6",
    publisher: "developaa",
    engines: { vscode: "^1.85.0" },
  };
  const packageJsonText = `${JSON.stringify(pkg, null, 2)}\n`;
  const inputs = {
    pkg,
    packageJsonText,
    readme: "# Readme\n",
    license: "MIT\n",
    outFiles: [
      { name: "extension.js", data: Buffer.from("exports.activate = () => {};\n") },
      { name: "collectors\\git.js", data: Buffer.from("exports.git = true;\n") },
    ],
  };
  const first = createVsixBuffer(inputs);
  const second = createVsixBuffer(inputs);
  assert.deepEqual(first, second);

  const entries = readZipEntries(first);
  assert.deepEqual([...entries.keys()], [
    "extension.vsixmanifest",
    "[Content_Types].xml",
    "extension/LICENSE.txt",
    "extension/package.json",
    "extension/readme.md",
    "extension/out/collectors/git.js",
    "extension/out/extension.js",
  ]);
  assert.equal(entries.get("extension/package.json").toString("utf8"), packageJsonText);
  assert.match(
    entries.get("extension.vsixmanifest").toString("utf8"),
    /Version="4\.5\.6"/
  );
});

test("packager writes matching VSIX and descriptor from local package metadata", async () => {
  const temporary = await mkdtemp(
    path.join(os.tmpdir(), "developaa-packager-test-")
  );
  try {
    const extensionDir = path.join(temporary, "extension");
    const connectorDir = path.join(temporary, "connector");
    await createExtensionFixture(extensionDir, "9.8.7");
    await mkdir(connectorDir, { recursive: true });
    await writeFixtureFile(
      extensionDir,
      "developaa-vscode-0.1.0.vsix",
      "stale extension copy"
    );
    await writeFixtureFile(
      connectorDir,
      "developaa-vscode-0.1.0.vsix",
      "stale bundled copy"
    );
    await writeFixtureFile(connectorDir, "connector.json", "{\"version\":\"0.1.0\"}");
    await writeFixtureFile(connectorDir, "README.md", "keep this resource note\n");

    const result = await packageVsix({
      compile: false,
      extensionDir,
      connectorDir,
    });
    assert.equal(result.fileName, "developaa-vscode-9.8.7.vsix");
    assert.equal(result.version, "9.8.7");
    assert.equal(result.entries, 7);
    assert.equal(result.extensionVsix, path.join(extensionDir, result.fileName));
    assert.equal(result.bundledVsix, path.join(connectorDir, result.fileName));

    const extensionDirectoryEntries = await readdir(extensionDir);
    const connectorDirectoryEntries = await readdir(connectorDir);
    assert.equal(extensionDirectoryEntries.includes("developaa-vscode-0.1.0.vsix"), false);
    assert.equal(connectorDirectoryEntries.includes("developaa-vscode-0.1.0.vsix"), false);
    assert.equal(connectorDirectoryEntries.includes("README.md"), true);

    const [extensionBytes, bundledBytes] = await Promise.all([
      readFile(result.extensionVsix),
      readFile(result.bundledVsix),
    ]);
    assert.deepEqual(extensionBytes, bundledBytes);
    assert.equal(extensionBytes.length, result.bytes);
    const entries = readZipEntries(extensionBytes);
    assert.equal(entries.has("extension/out/extension.js.map"), false);
    assert.equal(entries.has("extension/out/extension.js"), true);
    assert.equal(entries.has("extension/out/collectors/git.js"), true);

    const descriptor = JSON.parse(
      await readFile(path.join(connectorDir, "connector.json"), "utf8")
    );
    assert.deepEqual(descriptor, {
      schemaVersion: 1,
      extensionId: "developaa.developaa-vscode",
      publisher: "developaa",
      name: "developaa-vscode",
      displayName: "Developaa",
      version: "9.8.7",
      vsix: "developaa-vscode-9.8.7.vsix",
    });

    const repeated = await packageVsix({
      compile: false,
      extensionDir,
      connectorDir,
    });
    assert.equal(repeated.bytes, result.bytes);
    assert.deepEqual(await readFile(result.extensionVsix), extensionBytes);

    await createExtensionFixture(extensionDir, "9.8.8");
    const bumped = await packageVsix({
      compile: false,
      extensionDir,
      connectorDir,
    });
    assert.equal(bumped.fileName, "developaa-vscode-9.8.8.vsix");
    assert.equal(bumped.version, "9.8.8");
    assert.equal((await readdir(connectorDir)).includes("developaa-vscode-9.8.7.vsix"), false);
    assert.equal((await readdir(extensionDir)).includes("developaa-vscode-9.8.7.vsix"), false);
    const bumpedDescriptor = JSON.parse(
      await readFile(path.join(connectorDir, "connector.json"), "utf8")
    );
    assert.equal(bumpedDescriptor.version, "9.8.8");
    assert.equal(bumpedDescriptor.vsix, "developaa-vscode-9.8.8.vsix");
  } finally {
    await rm(temporary, { recursive: true, force: true });
  }
});

test("packager reports missing compiled output and missing local TypeScript clearly", async () => {
  const temporary = await mkdtemp(
    path.join(os.tmpdir(), "developaa-packager-error-test-")
  );
  try {
    const extensionDir = path.join(temporary, "extension");
    await mkdir(extensionDir, { recursive: true });
    await writeFixtureFile(
      extensionDir,
      "package.json",
      `${JSON.stringify({
        name: "developaa-vscode",
        displayName: "Developaa",
        version: "1.0.0",
        publisher: "developaa",
      }, null, 2)}\n`
    );
    await writeFixtureFile(extensionDir, "README.md", "# Readme\n");
    await writeFixtureFile(extensionDir, "LICENSE", "MIT\n");

    await assert.rejects(
      packageVsix({
        compile: false,
        extensionDir,
        connectorDir: path.join(temporary, "connector"),
      }),
      /Compiled extension entrypoint is missing/
    );

    await assert.rejects(
      packageVsix({
        compile: true,
        extensionDir,
        connectorDir: path.join(temporary, "connector"),
      }),
      /TypeScript is not installed for the VS Code extension/
    );
  } finally {
    await rm(temporary, { recursive: true, force: true });
  }
});

test("desktop source never hardcodes a versioned VSIX or old install command", async () => {
  const sourceRoot = path.join(repoRoot, "apps", "desktop", "src");
  const files = await listDesktopSourceFiles(sourceRoot);
  assert.ok(files.length > 0);
  for (const file of files) {
    const source = await readFile(file, "utf8");
    assert.doesNotMatch(
      source,
      /developaa-vscode-\d+\.\d+\.\d+[^"'\s`]*\.vsix/,
      `${path.relative(repoRoot, file)} hardcodes a versioned VSIX file name`
    );
    assert.doesNotMatch(
      source,
      /code\s+--install-extension|VSCODE_INSTALL_COMMAND/,
      `${path.relative(repoRoot, file)} hardcodes an editor install command`
    );
  }
});
