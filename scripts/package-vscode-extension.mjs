import { spawnSync } from "node:child_process";
import {
  mkdir,
  readFile,
  readdir,
  rm,
  stat,
  writeFile,
} from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { deflateRawSync } from "node:zlib";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const extensionRoot = path.join(root, "extensions", "vscode");
const connectorResourceRoot = path.join(
  root,
  "apps",
  "desktop",
  "src-tauri",
  "connector"
);

const CONTENT_TYPES_XML = `<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension=".js" ContentType="application/javascript"/><Default Extension=".json" ContentType="application/json"/><Default Extension=".md" ContentType="text/markdown"/><Default Extension=".txt" ContentType="text/plain"/><Default Extension=".vsixmanifest" ContentType="text/xml"/></Types>
`;

function xmlEscape(value) {
  return String(value ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&apos;");
}

export function renderVsixManifest(pkg) {
  const id = String(pkg.name ?? "").trim();
  const version = String(pkg.version ?? "").trim();
  const publisher = String(pkg.publisher ?? "").trim();
  if (!id || !version || !publisher) {
    throw new Error(
      "extensions/vscode/package.json must define name, version, and publisher"
    );
  }
  const engine = pkg.engines?.vscode ?? "*";
  const extensionKind = pkg.extensionKind?.[0] ?? "workspace";
  return `<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="${xmlEscape(id)}" Version="${xmlEscape(version)}" Publisher="${xmlEscape(publisher)}" />
    <DisplayName>${xmlEscape(pkg.displayName ?? id)}</DisplayName>
    <Description xml:space="preserve">${xmlEscape(pkg.description ?? "")}</Description>
    <Tags>${xmlEscape((pkg.keywords ?? []).join(","))}</Tags>
    <Categories>${xmlEscape((pkg.categories ?? []).join(","))}</Categories>
    <GalleryFlags>Public</GalleryFlags>
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="${xmlEscape(engine)}" />
      <Property Id="Microsoft.VisualStudio.Code.ExtensionDependencies" Value="" />
      <Property Id="Microsoft.VisualStudio.Code.ExtensionPack" Value="" />
      <Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="${xmlEscape(extensionKind)}" />
      <Property Id="Microsoft.VisualStudio.Code.LocalizedLanguages" Value="" />
      <Property Id="Microsoft.VisualStudio.Code.EnabledApiProposals" Value="" />
      <Property Id="Microsoft.VisualStudio.Code.ExecutesCode" Value="true" />
      <Property Id="Microsoft.VisualStudio.Services.GitHubFlavoredMarkdown" Value="true" />
      <Property Id="Microsoft.VisualStudio.Services.Content.Pricing" Value="Free"/>
    </Properties>
    <License>extension/LICENSE.txt</License>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code"/>
  </Installation>
  <Dependencies/>
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/readme.md" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Content.License" Path="extension/LICENSE.txt" Addressable="true" />
  </Assets>
</PackageManifest>
`;
}

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let index = 0; index < 256; index += 1) {
    let value = index;
    for (let bit = 0; bit < 8; bit += 1) {
      value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
    }
    table[index] = value >>> 0;
  }
  return table;
})();

export function crc32(buffer) {
  let crc = 0xffffffff;
  for (const byte of buffer) {
    crc = CRC32_TABLE[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/**
 * Builds a deterministic ZIP (stored/deflated) with fixed timestamps and
 * attributes. Used for the VSIX container; all inputs are ordered by callers.
 */
export function createZip(entries) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;
  const dosTime = 0;
  const dosDate = 0x0021; // 1980-01-01

  for (const entry of entries) {
    const name = Buffer.from(entry.name, "utf8");
    const data = Buffer.isBuffer(entry.data)
      ? entry.data
      : Buffer.from(entry.data);
    const crc = crc32(data);
    const compressed = deflateRawSync(data, { level: 9 });
    const useDeflate = compressed.length < data.length;
    const payload = useDeflate ? compressed : data;
    const method = useDeflate ? 8 : 0;

    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6);
    local.writeUInt16LE(method, 8);
    local.writeUInt16LE(dosTime, 10);
    local.writeUInt16LE(dosDate, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(payload.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(name.length, 26);
    local.writeUInt16LE(0, 28);
    localParts.push(local, name, payload);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(method, 10);
    central.writeUInt16LE(dosTime, 12);
    central.writeUInt16LE(dosDate, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(payload.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(name.length, 28);
    central.writeUInt16LE(0, 30);
    central.writeUInt16LE(0, 32);
    central.writeUInt16LE(0, 34);
    central.writeUInt16LE(0, 36);
    central.writeUInt32LE(0, 38);
    central.writeUInt32LE(offset, 42);
    centralParts.push(central, name);

    offset += local.length + name.length + payload.length;
  }

  const centralDirectory = Buffer.concat(centralParts);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(0, 4);
  end.writeUInt16LE(0, 6);
  end.writeUInt16LE(entries.length, 8);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(centralDirectory.length, 12);
  end.writeUInt32LE(offset, 16);
  end.writeUInt16LE(0, 20);

  return Buffer.concat([...localParts, centralDirectory, end]);
}

/**
 * Creates deterministic VSIX entries from package metadata and compiled files.
 * `outFiles` are relative to `extensions/vscode/out` (for example
 * `extension.js` or `collectors/git.js`).
 */
export function createVsixEntries({
  pkg,
  packageJsonText,
  readme,
  license,
  outFiles,
}) {
  const sortedOut = [...outFiles].sort((left, right) => {
    const a = left.name.replaceAll("\\", "/");
    const b = right.name.replaceAll("\\", "/");
    return a < b ? -1 : a > b ? 1 : 0;
  });
  return [
    { name: "extension.vsixmanifest", data: renderVsixManifest(pkg) },
    { name: "[Content_Types].xml", data: CONTENT_TYPES_XML },
    { name: "extension/LICENSE.txt", data: license },
    {
      name: "extension/package.json",
      data: packageJsonText ?? `${JSON.stringify(pkg, null, 2)}\n`,
    },
    { name: "extension/readme.md", data: readme },
    ...sortedOut.map((file) => ({
      name: `extension/out/${file.name.replaceAll("\\", "/")}`,
      data: file.data,
    })),
  ];
}

export function createVsixBuffer(inputs) {
  return createZip(createVsixEntries(inputs));
}

async function collectOutFiles(directory, prefix = "") {
  const entries = await readdir(directory, { withFileTypes: true });
  entries.sort((left, right) =>
    left.name < right.name ? -1 : left.name > right.name ? 1 : 0
  );
  const files = [];
  for (const entry of entries) {
    const relative = prefix ? `${prefix}/${entry.name}` : entry.name;
    const fullPath = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...(await collectOutFiles(fullPath, relative)));
    } else if (entry.isFile() && !entry.name.endsWith(".map")) {
      files.push({ name: relative, data: await readFile(fullPath) });
    }
  }
  return files;
}

async function removeMatching(directory, pattern) {
  let entries;
  try {
    entries = await readdir(directory, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    if (entry.isFile() && pattern.test(entry.name)) {
      await rm(path.join(directory, entry.name), { force: true });
    }
  }
}

export async function packageVsix({
  compile = true,
  extensionDir = extensionRoot,
  connectorDir = connectorResourceRoot,
} = {}) {
  const packageJsonPath = path.join(extensionDir, "package.json");
  const packageJsonText = await readFile(packageJsonPath, "utf8");
  const pkg = JSON.parse(packageJsonText);
  if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/.test(pkg.version ?? "")) {
    throw new Error(`Invalid extension version: ${pkg.version}`);
  }
  if (!pkg.name || !pkg.publisher) {
    throw new Error("Extension package.json must define name and publisher");
  }

  if (compile) {
    const tsc = path.join(
      extensionDir,
      "node_modules",
      "typescript",
      "bin",
      "tsc"
    );
    try {
      await stat(tsc);
    } catch {
      throw new Error(
        "TypeScript is not installed for the VS Code extension. Run `npm ci` in extensions/vscode first."
      );
    }
    const out = path.join(extensionDir, "out");
    await rm(out, { recursive: true, force: true });
    const result = spawnSync(process.execPath, [tsc, "-p", extensionDir], {
      cwd: extensionDir,
      encoding: "utf8",
      stdio: "inherit",
    });
    if (result.status !== 0) {
      throw new Error("VS Code extension compilation failed");
    }
  }

  const outDirectory = path.join(extensionDir, "out");
  let outFiles = [];
  try {
    outFiles = await collectOutFiles(outDirectory);
  } catch (error) {
    if (error?.code !== "ENOENT") {
      throw error;
    }
  }
  if (!outFiles.some((file) => file.name === "extension.js")) {
    throw new Error(
      `Compiled extension entrypoint is missing at ${path.join(outDirectory, "extension.js")}. Build extensions/vscode first.`
    );
  }
  const readmePath = path.join(extensionDir, "README.md");
  const licensePath = path.join(extensionDir, "LICENSE");
  const [readme, license] = await Promise.all([
    readFile(readmePath, "utf8"),
    readFile(licensePath, "utf8"),
  ]);

  const buffer = createVsixBuffer({
    pkg,
    packageJsonText,
    readme,
    license,
    outFiles,
  });
  const fileName = `${pkg.name}-${pkg.version}.vsix`;
  const extensionVsix = path.join(extensionDir, fileName);
  await removeMatching(extensionDir, /^developaa-vscode-.*\.vsix$/i);
  await writeFile(extensionVsix, buffer);

  await mkdir(connectorDir, { recursive: true });
  await removeMatching(connectorDir, /^developaa-vscode-.*\.vsix$/i);
  await rm(path.join(connectorDir, "connector.json"), { force: true });
  const bundledVsix = path.join(connectorDir, fileName);
  await writeFile(bundledVsix, buffer);
  const descriptor = {
    schemaVersion: 1,
    extensionId: `${pkg.publisher}.${pkg.name}`,
    publisher: pkg.publisher,
    name: pkg.name,
    displayName: pkg.displayName ?? pkg.name,
    version: pkg.version,
    vsix: fileName,
  };
  await writeFile(
    path.join(connectorDir, "connector.json"),
    `${JSON.stringify(descriptor, null, 2)}\n`
  );

  return {
    fileName,
    version: pkg.version,
    bytes: buffer.length,
    entries: outFiles.length + 5,
    extensionVsix,
    bundledVsix,
    descriptor,
  };
}

const isMain =
  process.argv[1] !== undefined &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);

if (isMain) {
  const args = new Set(process.argv.slice(2));
  try {
    const result = await packageVsix({ compile: !args.has("--no-compile") });
    console.log(
      `Packaged ${result.descriptor.extensionId} ${result.version} (${result.entries} entries, ${result.bytes} bytes)`
    );
    console.log(`  extension: ${path.relative(root, result.extensionVsix)}`);
    console.log(`  bundled:   ${path.relative(root, result.bundledVsix)}`);
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 1;
  }
}
