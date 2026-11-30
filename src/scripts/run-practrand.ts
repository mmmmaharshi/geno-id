import { execFileSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"

import { PINNED_VERSIONS, practrandInvocation } from "./local-tools.ts"
import { countVerdicts, parsePractrandOutput } from "./practrand-core.ts"

// Local driver for the PractRand randomness battery. PractRand is installed

// On the host (not in CI) and its output is written to a local file.

//

// PractRand reads raw random bytes, so the sample is the packed bit stream

// The same exporter produces for dieharder (`dieharder-common.ts`): the

// Random-field bits of each UUID, packed into a byte buffer rather than an

// ASCII "0"/"1" string.

//

// Usage: bun run src/scripts/run-practrand.ts [--bits N] [--tlmax N]

const root = path.resolve(import.meta.dirname, "..", "..")

const OUT = path.resolve(root, "results", "statistics", "practrand.txt")

const arg = (name: string, fallback: number): number => {
  const hit = process.argv.find((entry) => entry.startsWith(`--${name}=`))

  if (typeof hit !== "string") {
    return fallback
  }

  const n = Number(hit.slice(name.length + 3))

  if (Number.isInteger(n) && n > 0) {
    return n
  }

  return fallback
}

// Sample size, and the total number of bits PractRand is allowed to consume.

// PractRand's own test-length growth means a larger tlmax runs more tests.

const TARGET_BITS = arg("bits", 100_000_000)

const TL_MAX = arg("tlmax", 100_000_000)

const GENERATORS = ["v4", "rawv8", "genoid", "struct-dbkey"]

let prNative = true

const probeTool = (cmd: string, args: readonly string[]): boolean => {
  try {
    execFileSync(cmd, [...args], { stdio: "ignore" })

    return true
  } catch {
    return false
  }
}

const checkPractrand = (): boolean => {
  if (probeTool("RNG_test", ["-h"])) {
    prNative = true

    return true
  }

  if (probeTool("wsl", ["RNG_test", "-h"])) {
    prNative = false

    return true
  }

  console.error(
    "RNG_test (PractRand) not found. Build it on the host, then re-run:"
  )

  console.error(
    "  PractRand 0.96 source zip from https://sourceforge.net/projects/pracrand/files/, unzip + make;"
  )

  console.error("  Windows: run the build inside WSL, then re-run this script")

  process.exitCode = 1

  return false
}

const sampleFile = (gen: string): string =>
  path.resolve(root, "dist", `${gen}.dieharder.bin`)

const ensureSamples = async (): Promise<void> => {
  const missing = GENERATORS.filter((g) => !fs.existsSync(sampleFile(g)))

  if (missing.length === 0) {
    return
  }

  console.log(
    `Exporting ${missing.length} sample(s) at ${(TARGET_BITS / 1e6).toFixed(0)}M bits each...`
  )

  const { runExport } = await import("./dieharder-common.ts")

  await runExport(TARGET_BITS)
}

const runOne = (gen: string): string => {
  const file = sampleFile(gen)

  const bytes = fs.readFileSync(file)

  const toolArgs = ["-tl", "32", "-tlmax", String(TL_MAX)]

  const inv = practrandInvocation(prNative, "RNG_test", toolArgs)

  return execFileSync(inv.cmd, inv.args, {
    encoding: "utf8",
    input: bytes,
    maxBuffer: 64 * 1024 * 1024,
  })
}

const main = async (): Promise<void> => {
  if (!checkPractrand()) {
    return
  }

  await ensureSamples()

  let out = `## PractRand ${PINNED_VERSIONS.practrand} (${(TL_MAX / 1e6).toFixed(0)}M bit cap per generator)\n\n`

  out +=
    "Modern randomness suite run against the same packed random-field bit streams " +
    "as the dieharder battery. PractRand is installed on the host, not in CI.\n\n"

  out +=
    "| Generator | Test | p-value | Assessed p-value | Verdict |\n|---|---|---:|---:|---|\n"

  let totalPassed = 0

  let totalFailed = 0

  let totalUnassessed = 0

  let emptyRuns = 0

  for (const gen of GENERATORS) {
    const rows = parsePractrandOutput(runOne(gen))

    if (rows.length > 0) {
      const counts = countVerdicts(rows)

      totalPassed += counts.passed

      totalFailed += counts.failed

      totalUnassessed += counts.unassessed

      for (const row of rows) {
        out += `| ${gen} | ${row.name} | ${row.p} | ${row.assessedP} | ${row.verdict ?? "—"} |\n`
      }
    } else {
      // A run whose output yields no rows means the tool's output did not

      // Match the expected format. Counting that as a pass would be a false

      // Clean result, so it is recorded as an empty run and fails the script.

      emptyRuns += 1

      out += `| ${gen} | (no parsable results) | — | — | UNPARSED |\n`
    }
  }

  fs.mkdirSync(path.dirname(OUT), { recursive: true })

  fs.writeFileSync(OUT, out)

  console.log(`Wrote ${OUT}`)

  console.log(
    `\nSummary: ${totalPassed} passed, ${totalFailed} failed, ${totalUnassessed} unassessed, ${emptyRuns} unparsable run(s).`
  )

  if (emptyRuns > 0) {
    console.error(
      `\n${emptyRuns} generator(s) produced no parsable PractRand results — check the practrand install and the output format.`
    )

    process.exitCode = 1
  } else if (totalFailed > 0) {
    console.error(
      `\n${totalFailed} PractRand test(s) reported an unusual result.`
    )

    process.exitCode = 1
  }
}

await main()
