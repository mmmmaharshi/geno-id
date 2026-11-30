import fs from "node:fs"
import path from "node:path"
import { pathToFileURL } from "node:url"

import type { V8Layout } from "../../dist/algo.js"
import { genSeededStructured } from "./shared/export-bits.ts"
import { UNSEEDED_ARM_LABEL } from "./stats-evidence-core.ts"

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

const TARGET_BITS = Number(process.env.GENOID_TARGET_BITS ?? 10_000_000)

const SEED_ENV = process.env.GENOID_SEED

const BASE_SEED = SEED_ENV === undefined ? Number.NaN : Number(SEED_ENV)

for (const [index, layout] of layouts.entries()) {
  const randomBitsPerUuid = layout.fields

    .filter((f) => f.type === "random")

    .reduce((s, f) => s + f.length, 0)

  const n = Math.ceil(TARGET_BITS / randomBitsPerUuid)

  const parts: string[] = Array.from({ length: n }, () => "")

  let label = `arm=${UNSEEDED_ARM_LABEL}`

  let gen = (): string => genStructuredGenoID(layout)

  if (Number.isInteger(BASE_SEED)) {
    const seed = BASE_SEED + index

    label = `seeded seed=${seed}`

    const seeded = genSeededStructured(layout, seed)

    gen = (): string => seeded()
  }

  console.log(`layout=${layout.name} ${label}`)

  for (let i = 0; i < n; i += 1) {
    parts[i] = uuidToRandomBits(gen(), layout)
  }

  const all = parts.join("").slice(0, TARGET_BITS)

  const filePath = path.resolve(root, "dist", `struct-${layout.name}.bits.txt`)

  try {
    fs.writeFileSync(filePath, all, "utf8")

    console.log(
      `Wrote ${(all.length / 1e6).toFixed(2)}M random bits (${n.toLocaleString()} UUIDs) -> ${filePath}`
    )
  } catch (error) {
    console.error(`Failed to write ${filePath}: ${(error as Error).message}`)
  }
}

console.log("Done.")
