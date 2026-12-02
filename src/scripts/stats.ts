// PR gate: lightweight in-house battery (monobit + runs + chi-square +
// correlation, fanned across cores via stats-worker.ts). The full NIST SP
// 800-22 battery (src/scripts/nist-bridge.py) is nightly/weekly only and
// must stay off the PR path.
import os from "node:os"
import { Worker } from "node:worker_threads"

import { need } from "../shared/need.ts"
import { mapPool, waitForWorkerMessage } from "./shared/pool.ts"
import { nullValue } from "./shared/runtime-values.ts"
import { STANDARD_FREE_MASK, V7_FREE_MASK } from "./stats-core.ts"

console.log("=== Statistical randomness test suite ===")

console.log(
  "Free-bit mask excludes the 6 fixed version/variant bits: 122/128 bits tested per sample.\n"
)

const QUICK = process.argv.includes("--quick")

const DIV = QUICK ? 10 : 1

const N_MAIN = 1_000_000 / DIV

const N_LIGHT = 300_000 / DIV

const N_ASYNC = 20_000 / DIV

const runs = [
  {
    id: "genoid",
    label: "GenoID (proposed, GA-inspired, v8)",
    mask: STANDARD_FREE_MASK,
    n: N_MAIN,
  },

  {
    id: "v4",
    label: "crypto.randomUUID (v4)",
    mask: STANDARD_FREE_MASK,
    n: N_LIGHT,
  },

  {
    id: "v7",
    label: "UUIDv7 (custom, RFC 9562)",
    mask: V7_FREE_MASK,
    n: N_LIGHT,
  },

  {
    id: "mr",
    label: "Math.random (v4-format)",
    mask: STANDARD_FREE_MASK,
    n: N_LIGHT,
  },

  {
    id: "hash",
    label: "SHA-256 hash-derived (v5-style)",
    mask: STANDARD_FREE_MASK,
    n: N_ASYNC,
  },
]

type RunDef = (typeof runs)[number]

interface BatteryResult {
  avgByteEntropy: number

  chiResults: {
    chi2: number
    crit05: number
    df: number
    k: number
    p: number
    pos: number
  }[]

  corrFlags: { i: number; j: number; r: number; z: number }[]

  monobitP: number

  n: number

  nBits: number

  name: string

  runsP: number | null

  runsSkipped: boolean
}

// Run one battery in its own worker thread. The battery loop is CPU-bound

// Single-thread JS, so worker threads (not Promise.all) are what actually use

// Extra cores — mapPool fans the batteries out across all of them.

const runOneDef = async (r: RunDef): Promise<BatteryResult> => {
  const w = new Worker(new URL("stats-worker.ts", import.meta.url), {
    workerData: { id: r.id, label: r.label, mask: r.mask, n: r.n },
  })

  try {
    return await waitForWorkerMessage<BatteryResult>(w)
  } finally {
    await w.terminate()
  }
}

for (const r of runs) {
  console.log(`Running battery on ${r.label} (n=${r.n.toLocaleString()})...`)
}

const results = await mapPool(runs, runOneDef, Math.max(1, os.cpus().length))

const fmtP = (p: number | null): string => {
  if (p === nullValue) {
    return "n/a"
  }

  return p.toFixed(4)
}

console.log(
  "\n--- Monobit (frequency) + Runs test, concatenated free-bit stream ---"
)

for (const res of results) {
  console.log(`${res.name}:`)

  console.log(`  free bits tested: ${res.nBits.toLocaleString()}`)

  let monobitStatus = "FAIL"

  if (res.monobitP >= 0.01) {
    monobitStatus = "PASS"
  }

  console.log(
    `  monobit p-value: ${fmtP(res.monobitP)} ${monobitStatus} (alpha=0.01)`
  )

  let runsText = "skipped (bit balance pre-test failed)"

  if (!res.runsSkipped) {
    let runsStatus = "FAIL"

    if (need(res.runsP) >= 0.01) {
      runsStatus = "PASS"
    }

    runsText = `${fmtP(res.runsP)} ${runsStatus} (alpha=0.01)`
  }

  console.log(`  runs p-value: ${runsText}`)
}

console.log(
  "\n--- Per-byte-position chi-square uniformity (3 worst positions per algo) ---"
)

for (const res of results) {
  const failCount = res.chiResults.filter((c) => c.chi2 > c.crit05).length

  const failPositions = res.chiResults
    .filter((c) => c.chi2 > c.crit05)
    .map((c) => c.pos)

  const sorted = [...res.chiResults]

    .toSorted((a, b) => b.chi2 / b.df - a.chi2 / a.df)

    .slice(0, 3)

  console.log(
    `${res.name}: ${failCount}/${
      res.chiResults.length
    } positions fail at alpha=0.05 (positions: [${failPositions.join(",")}])`
  )

  for (const c of sorted) {
    let chiStatus = "FAIL"

    if (c.chi2 <= c.crit05) {
      chiStatus = "PASS"
    }

    console.log(
      `  byte[${c.pos}] (df=${c.df}): chi2=${c.chi2.toFixed(
        2
      )}, crit(a=0.05)=${c.crit05.toFixed(2)}, p=${fmtP(c.p)} ${chiStatus}`
    )
  }
}

console.log(
  "\n--- Pairwise byte-position correlation, GenoID only (flags |z|>3.5 across 120 pairs) ---"
)

const geno = need(results[0])

if (geno.corrFlags.length === 0) {
  console.log("  none flagged.")
} else {
  for (const f of geno.corrFlags) {
    console.log(
      `  byte[${f.i}] vs byte[${f.j}]: r=${f.r.toFixed(4)}, z=${f.z.toFixed(2)}`
    )
  }
}

console.log(
  "\n--- Shannon entropy estimate, avg over fully-free bytes (max 8.0000 bits/byte) ---"
)

for (const res of results) {
  console.log(`${res.name}: ${res.avgByteEntropy.toFixed(4)} bits/byte`)
}

console.log("\nDone.")
