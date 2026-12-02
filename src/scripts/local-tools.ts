// Shared home for local-only heavy-suite drivers (dieharder, PractRand,
// TestU01). Driver contracts, kept here so the three runners cannot drift:
// samples travel over stdin (PractRand reads RNG_test stdin bytes; the
// dieharder/TestU01 runners pipe sample files the same way), and TestU01
// stages SmallCrush then Crush then BigCrush, never per-change or in CI.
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

const nativeOrWsl = (
  native: boolean,
  cmd: string,
  args: readonly string[],
  extra?: { stdin?: "pipe" }
): ToolInvocation => {
  if (native) {
    return { args: [...args], cmd, ...extra }
  }

  return { args: [cmd, ...args], cmd: "wsl", ...extra }
}

export const dieharderInvocation = (native: boolean): ToolInvocation =>
  nativeOrWsl(native, "dieharder", ["-V"])

export const practrandInvocation = (
  native: boolean,
  tool: string,
  toolArgs: readonly string[]
): ToolInvocation => nativeOrWsl(native, tool, toolArgs, { stdin: "pipe" })

export const TESTU01_SUITE_ORDER = ["smallcrush", "crush", "bigcrush"] as const

export type TestU01Suite = (typeof TESTU01_SUITE_ORDER)[number]

export const testu01Invocation = (
  native: boolean,
  suite: TestU01Suite,
  sampleFile: string
): ToolInvocation => nativeOrWsl(native, suite, [sampleFile], { stdin: "pipe" })

export const dieharderFullInvocation = (native: boolean): ToolInvocation =>
  nativeOrWsl(native, "dieharder", ["-a"])

export interface HeavyGate {
  gateClean: boolean

  weekly: boolean
}

export const parseHeavyGate = (argv: readonly string[]): HeavyGate => ({
  gateClean: !argv.includes("--gate-fail"),

  weekly: argv.includes("--weekly"),
})

export const PRACTRAND_WSL_BUILD = "~/genoid-suites/RNG_test"

export const resolvePractRandWslTool = (
  probe: (args: readonly string[]) => boolean
): string | null => {
  if (probe(["RNG_test", "-h"])) {
    return "RNG_test"
  }

  if (probe(["sh", "-c", `${PRACTRAND_WSL_BUILD} -h`])) {
    return PRACTRAND_WSL_BUILD
  }

  return null
}

export const practrandTlmaxExp = (
  tlmaxBits: number,
  fileBytes: number
): number =>
  Math.max(
    1,
    Math.floor(Math.log2(Math.min(Math.floor(tlmaxBits / 8), fileBytes)))
  )

export const PRACTRAND_TARGET_BITS = 34_359_738_368

export const PRACTRAND_STAGES = [100_000_000, PRACTRAND_TARGET_BITS] as const

export const nextPractrandTlmax = (
  completed: readonly number[],
  target: number = PRACTRAND_TARGET_BITS
): number | null => {
  for (const stage of PRACTRAND_STAGES) {
    const tlmax = stage === PRACTRAND_TARGET_BITS ? target : stage

    if (!completed.includes(tlmax)) {
      return tlmax
    }
  }

  return null
}
