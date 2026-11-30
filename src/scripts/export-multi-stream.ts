import fs from "node:fs"
import path from "node:path"
import { pathToFileURL } from "node:url"

import type { V8Layout } from "../../dist/algo.js"
import { genSeededStructured } from "./shared/export-bits.ts"
import {
  SEEDED_STREAM_SEEDS,
  UNSEEDED_ARM_LABEL,
} from "./stats-evidence-core.ts"

const __dirname = import.meta.dirname

const root = path.resolve(__dirname, "..", "..")

const algo = (await import(
  pathToFileURL(path.resolve(root, "dist/algo.js")).href
)) as {
  genStructuredGenoID: (l: V8Layout) => string

  uuidToRandomBits: (uuid: string, layout: V8Layout) => string

  DBKEY_LAYOUT: V8Layout

  MULTITENANT_LAYOUT: V8Layout

  EVENTSOURCING_LAYOUT: V8Layout
}

const {
  genStructuredGenoID,
  uuidToRandomBits,
  DBKEY_LAYOUT,
  MULTITENANT_LAYOUT,
  EVENTSOURCING_LAYOUT,
} = algo

const layouts: V8Layout[] = [
  DBKEY_LAYOUT,
  MULTITENANT_LAYOUT,
  EVENTSOURCING_LAYOUT,
]

const TARGET_BITS = Number(process.env.GENOID_TARGET_BITS ?? 1_000_000)

const STREAMS = Number(process.env.GENOID_STREAMS ?? 10)

const SEEDED = process.env.GENOID_SEEDED === "1"

for (const layout of layouts) {
  const randomBitsPerUuid = layout.fields

    .filter((f) => f.type === "random")

    .reduce((s, f) => s + f.length, 0)

  const n = Math.ceil(TARGET_BITS / randomBitsPerUuid)

  for (let s = 0; s < STREAMS; s += 1) {
    const parts: string[] = Array.from({ length: n }, () => "")

    let label = `arm=${UNSEEDED_ARM_LABEL}`

    let gen = (): string => genStructuredGenoID(layout)

    if (SEEDED) {
      const seed = SEEDED_STREAM_SEEDS[s]

      if (seed === undefined) {
        throw new RangeError(
          `GENOID_SEEDED stream ${s} exceeds the frozen seed list (${SEEDED_STREAM_SEEDS.length} seeds); extend SEEDED_STREAM_SEEDS first`
        )
      }

      label = `seeded seed=${seed}`

      const seeded = genSeededStructured(layout, seed)

      gen = (): string => seeded()
    }

    for (let i = 0; i < n; i += 1) {
      parts[i] = uuidToRandomBits(gen(), layout)
    }

    const all = parts.join("").slice(0, TARGET_BITS)

    const filePath = path.resolve(
      root,
      "dist",
      `struct-${layout.name}-s${s}.bits.txt`
    )

    fs.writeFileSync(filePath, all, "utf8")

    console.log(
      `Wrote ${layout.name} stream ${s}: ${all.length} bits (${n} UUIDs) ${label}`
    )
  }
}

console.log(
  `Done. ${STREAMS} streams x ${layouts.length} layouts = ${STREAMS * layouts.length} files.`
)
