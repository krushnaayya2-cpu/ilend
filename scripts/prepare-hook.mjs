// Build agentbar-hook and put it where Tauri expects a bundled program:
// src-tauri/binaries/agentbar-hook-<target triple>[.exe]. The installer puts it next to AgentBar.exe.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const release = process.argv.includes("--release");
const triple = process.env.TAURI_ENV_TARGET_TRIPLE ||
  execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/host: (\S+)/)[1];
const args = ["build", "-p", "agentbar-hook", "--target", triple];
if (release) args.push("--release");
execFileSync("cargo", args, { cwd: root, stdio: "inherit" });
const ext = triple.includes("windows") ? ".exe" : "";
const from = join(root, "target", triple, release ? "release" : "debug", `agentbar-hook${ext}`);
mkdirSync(join(root, "src-tauri", "binaries"), { recursive: true });
copyFileSync(from, join(root, "src-tauri", "binaries", `agentbar-hook-${triple}${ext}`));
console.log("agentbar-hook ready for", triple);
