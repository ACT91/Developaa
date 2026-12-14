import { createHash } from "node:crypto";
import { readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";

const releaseDirectory = path.resolve(process.argv[2] ?? "release-assets");

async function listFiles(directory) {
  const entries = await readdir(directory, { withFileTypes: true });
  const files = [];
  for (const entry of entries) {
    const entryPath = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...(await listFiles(entryPath)));
    } else if (entry.isFile() && entry.name !== "SHA256SUMS") {
      files.push(entryPath);
    }
  }
  return files;
}

const files = (await listFiles(releaseDirectory)).sort((left, right) =>
  left.localeCompare(right),
);
if (files.length === 0) {
  throw new Error(`No release files found under ${releaseDirectory}`);
}

const lines = [];
for (const file of files) {
  const digest = createHash("sha256").update(await readFile(file)).digest("hex");
  const relativePath = path.relative(releaseDirectory, file).split(path.sep).join("/");
  if (relativePath.includes("/")) {
    throw new Error(
      `Release assets must be flat before generating SHA256SUMS: ${relativePath}`,
    );
  }
  lines.push(`${digest}  ${relativePath}`);
}

await writeFile(path.join(releaseDirectory, "SHA256SUMS"), `${lines.join("\n")}\n`);
console.log(`Wrote SHA256SUMS for ${files.length} release files.`);
