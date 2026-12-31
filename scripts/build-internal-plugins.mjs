import { copyFile, mkdir, rm } from "node:fs/promises";
import { execFileSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const manifest = path.join(root, "plugins/internal/Cargo.toml");
const targetRoot = path.join(root, "plugins/internal/target/wasm32-wasip2/release");
const internal = path.join(root, "plugins/internal");
const binary = path.join(root, "target/debug", process.platform === "win32" ? "developaa.exe" : "developaa");

function run(command, args, cwd = root) {
  execFileSync(command, args, { cwd, stdio: "inherit" });
}

run("cargo", ["build", "--locked", "--release", "--workspace", "--target", "wasm32-wasip2", "--manifest-path", manifest, "-j", "1"]);
run("cargo", ["build", "--locked", "-p", "developaa-daemon", "--bins", "-j", "1"]);

for (const plugin of [
  { package: "workspace-overview", library: "workspace_overview", file: "workspace-overview-0.1.0.dap" },
  { package: "git-hygiene", library: "git_hygiene", file: "git-hygiene-0.1.0.dap" },
  { package: "security-xss", library: "security_xss", file: "security-xss-0.1.0.dap" },
]) {
  const packageDirectory = path.join(internal, plugin.package, "package");
  const component = path.join(targetRoot, `${plugin.library}.wasm`);
  const outputDirectory = path.join(internal, "dist");
  const outputPackage = path.join(outputDirectory, plugin.file);
  await mkdir(outputDirectory, { recursive: true });
  await copyFile(component, path.join(packageDirectory, "plugin.wasm"));
  await rm(outputPackage, { force: true });
  run(binary, ["plugin", "pack", packageDirectory, outputPackage]);
  run(binary, ["plugin", "validate", outputPackage]);
}

console.log("Built and validated all internal WASM plugin packages.");
