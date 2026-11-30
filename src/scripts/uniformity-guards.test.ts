/// <reference types="node" />

import assert from "node:assert/strict"
import path from "node:path"
import { test } from "node:test"
import { pathToFileURL } from "node:url"

import type { V8Layout } from "../../dist/algo.js"

interface UniformityRow {
  readonly detail: string

  readonly kind: string

  readonly name: string

  readonly uniform: boolean
}

interface GuardsAlgo {
  readonly DBKEY_LAYOUT: V8Layout

  readonly MULTITENANT_LAYOUT: V8Layout

  completeLayout: (name: string, fields: readonly unknown[]) => V8Layout

  genStructuredDirect: (layout: V8Layout) => string

  layoutUniformityReport: (layout: V8Layout) => UniformityRow[]

  readStructured: (uuid: string, layout: V8Layout) => Record<string, number>
}

const root = path.resolve(import.meta.dirname, "..", "..")

const algo = (await import(
  pathToFileURL(path.resolve(root, "dist/algo.js")).href
)) as GuardsAlgo

void test("dbkey shard reports exactly uniform bounded draws", () => {
  const rows = algo.layoutUniformityReport(algo.DBKEY_LAYOUT)

  const shard = rows.find((row) => row.name === "shard")

  assert.equal(shard?.kind, "allowed-set")
  assert.equal(shard?.uniform, true)
  assert.match(shard?.detail ?? "", /bounded/u)
})

void test("power-of-two allowed-set reports exact", () => {
  const layout = algo.completeLayout("exact8", [
    {
      constraint: { allowed: [0, 1, 2, 3, 4, 5, 6, 7] },
      length: 3,
      name: "s",
      start: 0,
      type: "shard",
    },
  ])

  const rows = algo.layoutUniformityReport(layout)

  assert.equal(rows.find((row) => row.name === "s")?.uniform, true)
})

void test("range branch reports exactly uniform bounded draws", () => {
  const layout = algo.completeLayout("rng", [
    {
      constraint: { max: 5, min: 1 },
      length: 8,
      name: "r",
      start: 0,
      type: "shard",
    },
  ])

  const rows = algo.layoutUniformityReport(layout)

  const row = rows.find((item) => item.name === "r")

  assert.equal(row?.kind, "range")
  assert.equal(row?.uniform, true)
  assert.match(row?.detail ?? "", /bounded/u)
})

void test("multitenant exact fields report exact", () => {
  const rows = algo.layoutUniformityReport(algo.MULTITENANT_LAYOUT)

  for (const row of rows.filter((item) => item.kind === "allowed-set")) {
    assert.equal(row.uniform, true)
  }
})

void test("direct construction emits valid v8", () => {
  for (let i = 0; i < 200; i += 1) {
    const uuid: string = algo.genStructuredDirect(algo.DBKEY_LAYOUT)

    assert.equal(uuid[14], "8")

    const v = algo.readStructured(uuid, algo.DBKEY_LAYOUT)

    assert.ok([1, 2, 3, 4, 5].includes(v.shard))
  }
})
