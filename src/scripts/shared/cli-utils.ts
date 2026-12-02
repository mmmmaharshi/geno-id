import { execFileSync } from "node:child_process"
// Cross-cutting helpers shared by scripts/*.ts CLIs (provenance, runtime
// Labels, seeded RNG). Each function here previously existed as 2-3
// Byte-identical copies; this module is the single home. Side-effect free on
// Import so tests can use it without running any CLI.

// Commit SHA of the working tree, or "unknown" when git is unavailable

// (release tarballs, PATH-less CI). Pass the repo root explicitly.

export { mulberry32 } from "./seeded.ts"
export const gitSha = (root: string): string => {
  try {
    return execFileSync("git", ["rev-parse", "HEAD"], {
      cwd: root,
      encoding: "utf8",
    }).trim()
  } catch {
    return "unknown"
  }
}

// Artifact runtime label for environment blocks.

export const runtimeVersion = (): string => {
  const bun = (globalThis as { Bun?: { version: string } }).Bun

  if (bun) {
    return `Bun ${bun.version}`
  }

  return `Node ${process.version}`
}
