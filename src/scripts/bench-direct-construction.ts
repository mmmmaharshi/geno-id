import { writeFileSync } from "node:fs"
import path from "node:path"
import { performance } from "node:perf_hooks"
import { pathToFileURL } from "node:url"

import type { V8Layout } from "../../dist/algo.js"

interface BenchAlgo {
  readonly DBKEY_LAYOUT: V8Layout

  readonly MULTITENANT_LAYOUT: V8Layout

  genStructuredDirect: (layout: V8Layout) => string

  genStructuredGenoID: (layout: V8Layout) => string

  layoutUniformityReport: (layout: V8Layout) => { readonly name: string; readonly uniform: boolean }[]

  readStructured: (uuid: string, layout: V8Layout) => Record<string, number>
}

const root = path.resolve(import.meta.dirname, "..", "..")

const algo = (await import(
  pathToFileURL(path.join(root, "dist/algo.js")).href
)) as BenchAlgo

const N = Math.max(1000, Number(process.env.DIRECT_N ?? 20_000))

interface DirectRow {
  readonly directInvalid: number

  readonly directOpsPerSec: number

  readonly layout: string

  readonly nonUniformFields: string[]

  readonly sharedOpsPerSec: number
}

const rows: DirectRow[] = []

for (const layout of [algo.DBKEY_LAYOUT, algo.MULTITENANT_LAYOUT]) {
  const rep = algo.layoutUniformityReport(layout)

  let start = performance.now()

  for (let i = 0; i < N; i += 1) {
    algo.genStructuredGenoID(layout)
  }

  const sharedMs = performance.now() - start

  start = performance.now()

  let bad = 0

  for (let i = 0; i < N; i += 1) {
    const uuid: string = algo.genStructuredDirect(layout)

    if (uuid[14] !== "8") {
      bad += 1
    }

    const v = algo.readStructured(uuid, layout)

    for (const f of layout.fields) {
      const allowed = f.constraint?.allowed

      if (allowed && allowed.length > 0 && !allowed.includes(v[f.name])) {
        bad += 1
      }
    }
  }

  const directMs = performance.now() - start

  rows.push({
    directInvalid: bad,
    directOpsPerSec: Math.round(N / (directMs / 1000)),
    layout: layout.name,
    nonUniformFields: rep.filter((r) => !r.uniform).map((r) => r.name),
    sharedOpsPerSec: Math.round(N / (sharedMs / 1000)),
  })
}

const out = {
  experiment: "direct-construction",
  generatedAt: new Date().toISOString(),
  nPerLayoutPerArm: N,
  rows,
}

writeFileSync(
  path.join(root, "results/direct-construction.json"),
  JSON.stringify(out, null, 2)
)

console.log(JSON.stringify(rows, null, 2))
