import { readFileSync, writeFileSync } from "node:fs"
import path from "node:path"

import { isArray, isRecord } from "../shared/need.ts"

const root = path.resolve(import.meta.dirname, "..", "..")

const raw: unknown = JSON.parse(
  readFileSync(path.join(root, "results/all-results.json"), "utf8")
)

interface WelchItem {
  readonly name: string

  readonly welchP: number
}

const items: WelchItem[] = []

const walk = (x: unknown): void => {
  if (isArray(x)) {
    for (const v of x) {
      walk(v)
    }

    return
  }

  if (isRecord(x)) {
    if (typeof x.welchP === "number" && typeof x.name === "string") {
      items.push({ name: x.name, welchP: x.welchP })
    }

    for (const v of Object.values(x)) {
      walk(v)
    }
  }
}

walk(raw)

const m = items.length

const sorted = items.toSorted((a, b) => a.welchP - b.welchP)

let running = 0

const rows = sorted.map((it, rank) => {
  const adj = Math.min(1, it.welchP * (m - rank))

  running = Math.max(running, adj)

  return {
    holmP: running,
    name: it.name,
    sigHolm005: running < 0.05,
    welchP: it.welchP,
  }
})

const out = {
  alpha: 0.05,
  experiment: "throughput-holm",
  m,
  method: "Holm-Bonferroni over all welchP in all-results.json",
  rows,
}

writeFileSync(
  path.join(root, "results/throughput-holm.json"),
  JSON.stringify(out, null, 2)
)

const sig = rows.filter((r) => r.sigHolm005).length

console.log(`m=${String(m)} sig=${String(sig)}/${String(m)}`)
