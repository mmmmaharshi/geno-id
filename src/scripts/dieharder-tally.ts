import { readFileSync, writeFileSync } from "node:fs"
import path from "node:path"

const root = path.resolve(import.meta.dirname, "..", "..")

const md: string = readFileSync(
  path.join(root, "results/dieharder-results.md"),
  "utf8"
)

interface Tally {
  FAILED: number

  PASSED: number

  WEAK: number

  rows: number

  unanimous5of5: number
}

const per: Record<string, Tally> = {}

let rows = 0

let partial = 0

for (const line of md.split("\n")) {
  if (!line.startsWith("| ")) {
    continue
  }

  const cells = line.split("|").map((s) => s.trim())

  const genRaw = cells.at(1)

  const assessRaw = cells.at(4)

  const trialsRaw = cells.at(5)

  if (genRaw === "Generator" || (genRaw ?? "").startsWith("---")) {
    continue
  }

  const gen: string = genRaw ?? ""

  const assess: string = (assessRaw ?? "").toUpperCase()

  const trials: string = trialsRaw ?? ""

  if (gen === "" || assess === "" || gen.includes("---")) {
    continue
  }

  rows += 1

  per[gen] ??= { FAILED: 0, PASSED: 0, WEAK: 0, rows: 0, unanimous5of5: 0 }

  per[gen].rows += 1

  if (assess.startsWith("PASS")) {
    per[gen].PASSED += 1
  } else if (assess.startsWith("WEAK")) {
    per[gen].WEAK += 1
  } else if (assess.startsWith("FAIL")) {
    per[gen].FAILED += 1
  }

  if (trials.startsWith("5/5")) {
    per[gen].unanimous5of5 += 1
  } else {
    partial += 1
  }
}

const out = {
  experiment: "dieharder-tally",
  per,
  rows,
  rowsWithSplitTrials: partial,
  selectionRule:
    "curated diehard+STS subset, 12.5MB per generator per trial, 5 trials, modal assessment per row",
  source: "results/dieharder-results.md",
}

writeFileSync(
  path.join(root, "results/dieharder-tally.json"),
  JSON.stringify(out, null, 2)
)

console.log(JSON.stringify(out, null, 2))
