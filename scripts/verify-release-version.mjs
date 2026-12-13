import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

async function readJson(relativePath) {
  return JSON.parse(await readFile(path.join(root, relativePath), "utf8"));
}

async function cargoVersion(relativePath, section) {
  const content = await readFile(path.join(root, relativePath), "utf8");
  const header = `[${section}]`;
  const start = content.indexOf(header);
  if (start < 0) {
    throw new Error(`${relativePath} is missing [${section}]`);
  }
  const remainder = content.slice(start + header.length);
  const nextSection = remainder.search(/^\[[^\]]+\]/m);
  const block = nextSection < 0 ? remainder : remainder.slice(0, nextSection);
  const version = block.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
  if (!version) {
    throw new Error(`${relativePath} [${section}] is missing version`);
  }
  return version;
}

const versions = [
  ["Cargo workspace", await cargoVersion("Cargo.toml", "workspace.package")],
  [
    "Desktop Rust package",
    await cargoVersion("apps/desktop/src-tauri/Cargo.toml", "package"),
  ],
  ["Tauri bundle", (await readJson("apps/desktop/src-tauri/tauri.conf.json")).version],
  ["Desktop frontend", (await readJson("apps/desktop/package.json")).version],
  ["Desktop npm lock", (await readJson("apps/desktop/package-lock.json")).version],
  ["VS Code extension", (await readJson("extensions/vscode/package.json")).version],
  [
    "VS Code npm lock",
    (await readJson("extensions/vscode/package-lock.json")).version,
  ],
];

const expected = process.argv[2]?.replace(/^v/, "");
if (expected && !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/.test(expected)) {
  throw new Error(`Release version is not valid SemVer: ${expected}`);
}

const mismatches = versions.filter(([, version]) => version !== versions[0][1]);
if (mismatches.length > 0) {
  throw new Error(
    `Release versions are not aligned: ${versions.map(([name, version]) => `${name}=${version}`).join(", ")}`,
  );
}
if (expected && versions[0][1] !== expected) {
  throw new Error(
    `Tag version ${expected} does not match repository version ${versions[0][1]}`,
  );
}

console.log(`All release components use version ${versions[0][1]}.`);
