// Shared home for local-only heavy-suite drivers (dieharder, PractRand,
// TestU01). Driver contracts, kept here so the three runners cannot drift:
// samples travel over stdin (PractRand reads RNG_test stdin bytes; the
// dieharder/TestU01 runners pipe sample files the same way), and TestU01
// runs SmallCrush only -- Crush/BigCrush stay hand-run and are refused by
// run-testu01.sh, never per-change or in CI.
import { execFileSync, spawnSync } from "node:child_process"

export const PINNED_VERSIONS = {
  dieharder: "3.31.1",
  practrand: "0.96",
  testu01: "1.2.3",
} as const

export const probeToolAvailable = (
  cmd: string,
  args: readonly string[]
): boolean => {
  try {
    execFileSync(cmd, [...args], { stdio: "ignore" })

    return true
  } catch {
    return false
  }
}

export const probeCommandText = (
  cmd: string,
  args: readonly string[]
): string | null => {
  const r = spawnSync(cmd, [...args], { encoding: "utf8", stdio: "pipe" })

  if (r.error || r.status !== 0) {
    return null
  }

  if (typeof r.stdout !== "string") {
    return null
  }

  return r.stdout
}

export const parseDieharderVersion = (output: string): string | null => {
  const hit = /\d+\.\d+\.\d+/u.exec(output)

  if (hit) {
    return hit[0]
  }

  return null
}

export interface ToolInvocation {
  args: string[]
  cmd: string
  stdin?: "pipe"
}

export const dieharderInvocation = (native: boolean): ToolInvocation => {
  if (native) {
    return { args: ["-V"], cmd: "dieharder" }
  }

  return { args: ["dieharder", "-V"], cmd: "wsl" }
}

export const practrandInvocation = (
  native: boolean,
  tool: string,
  toolArgs: readonly string[]
): ToolInvocation => {
  if (native) {
    return { args: [...toolArgs], cmd: tool, stdin: "pipe" }
  }

  return { args: [tool, ...toolArgs], cmd: "wsl", stdin: "pipe" }
}
