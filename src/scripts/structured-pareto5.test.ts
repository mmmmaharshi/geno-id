/// <reference types="node" />
import assert from "node:assert/strict"
import path from "node:path"
import { test } from "node:test"
import { pathToFileURL } from "node:url"

import { mulberry32 } from "./shared/cli-utils.ts"

const nullValue: null = JSON.parse("null") as null

const __dirname = import.meta.dirname

const root = path.resolve(__dirname, "..", "..")

const algo: unknown = await import(
  pathToFileURL(path.resolve(root, "dist/algo.js")).href
)

const {
  completeLayout,
  repairConstraints,
  getFieldValue,
  readStructured,
  genStructuredGenoID,
  genStructuredDirect,
  getStructuredGenerationMode,
  configureRandom,
  resetSeededState,
} = algo as {
  completeLayout: (name: string, core: unknown[]) => Layout
  repairConstraints: (l: Layout, b: Uint8Array) => number
  getFieldValue: (b: Uint8Array, f: unknown) => bigint
  uuidToBytes: (u: string) => Uint8Array
  readStructured: (uuid: string, l: Layout) => Record<string, number>
  genStructuredGenoID: (l: Layout) => string
  genStructuredDirect: (l: Layout) => string
  getStructuredGenerationMode: () => string
  configureRandom: (fn: ((buf: Uint8Array) => void) | null) => void
  resetSeededState: () => void
}

interface Layout {
  readonly name: string
  readonly fields: {
    readonly name: string
    readonly start: number
    readonly length: number
    readonly type: string
  }[]
}

const UUID_V8_RE =
  /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/u

const BIG_ALLOWED = [
  3, 11, 23, 37, 51, 67, 83, 97, 113, 127, 151, 173, 191, 211, 229, 251,
]

const bigLayout = (): Layout =>
  completeLayout("pareto5-big-allowed", [
    {
      constraint: { allowed: BIG_ALLOWED },
      length: 8,
      name: "cell",
      start: 0,
      type: "shard",
    },
  ])

const cellField = (layout: Layout): unknown =>
  layout.fields.find((f) => f.name === "cell")

void test("repair: >8 allowed set keeps index-modulo result", () => {
  const layout = bigLayout()
  const field = cellField(layout)
  assert.equal(BIG_ALLOWED.length, 16)
  assert.ok(BIG_ALLOWED.length > 8, "fixture must exercise the large-set path")
  assert.equal(Number(getFieldValue(new Uint8Array(16), field)), 0)
  const bytes = new Uint8Array(16)
  bytes[0] = 3
  assert.equal(repairConstraints(layout, bytes), 0)
  assert.equal(Number(getFieldValue(bytes, field)), 3)
  bytes[0] = 4
  assert.equal(repairConstraints(layout, bytes), 1)
  assert.equal(Number(getFieldValue(bytes, field)), BIG_ALLOWED[4 % 16])
  bytes[0] = 255
  assert.equal(repairConstraints(layout, bytes), 1)
  assert.equal(Number(getFieldValue(bytes, field)), 251)
  for (let v = 0; v < 256; v += 1) {
    const trial = new Uint8Array(16)
    trial[0] = v
    const expected = BIG_ALLOWED.includes(v) ? v : BIG_ALLOWED[v % 16]
    const repairs = repairConstraints(layout, trial)
    assert.equal(
      Number(getFieldValue(trial, field)),
      expected,
      `value ${v} must repair to the index-modulo member`
    )
    assert.equal(repairs, BIG_ALLOWED.includes(v) ? 0 : 1)
  }
})

void test("repair: large allowed set composes with 0 mismatches", () => {
  const layout = bigLayout()
  for (let i = 0; i < 1500; i += 1) {
    const fields = readStructured(genStructuredGenoID(layout), layout)
    assert.ok(
      BIG_ALLOWED.includes(fields.cell),
      `cell=${fields.cell} not in the allowed set`
    )
  }
})

void test("direct: uniform draws stay within declared bounds", () => {
  const layout = completeLayout("pareto5-direct", [
    {
      constraint: { allowed: [5, 15, 25, 35, 45, 55, 65, 75, 85, 95] },
      length: 8,
      name: "cell",
      start: 0,
      type: "shard",
    },
    {
      constraint: { max: 245, min: 10 },
      length: 8,
      name: "win",
      start: 8,
      type: "shard",
    },
  ])
  const rand = mulberry32(0x9e_37_79_b9)
  configureRandom((buf: Uint8Array): void => {
    for (let i = 0; i < buf.length; i += 1) {
      buf[i] = Math.trunc(rand() * 256)
    }
  })
  try {
    for (let i = 0; i < 2000; i += 1) {
      const fields = readStructured(genStructuredDirect(layout), layout)
      assert.ok(
        [5, 15, 25, 35, 45, 55, 65, 75, 85, 95].includes(fields.cell),
        `cell=${fields.cell} outside the allowed set`
      )
      assert.ok(
        fields.win >= 10 && fields.win <= 245,
        `win=${fields.win} outside [10, 245]`
      )
    }
  } finally {
    configureRandom(nullValue)
    resetSeededState()
  }
})

void test("direct: batched draws cut entropy-fill calls", () => {
  const layout = completeLayout("pareto5-direct-fill", [
    {
      constraint: { allowed: [5, 15, 25, 35, 45, 55, 65, 75, 85, 95] },
      length: 8,
      name: "cell",
      start: 0,
      type: "shard",
    },
    {
      constraint: { max: 245, min: 10 },
      length: 8,
      name: "win",
      start: 8,
      type: "shard",
    },
  ])
  const rand = mulberry32(0x12_34_56_78)
  let fills = 0
  configureRandom((buf: Uint8Array): void => {
    fills += 1
    for (let i = 0; i < buf.length; i += 1) {
      buf[i] = Math.trunc(rand() * 256)
    }
  })
  try {
    for (let i = 0; i < 200; i += 1) {
      genStructuredDirect(layout)
    }
  } finally {
    configureRandom(nullValue)
    resetSeededState()
  }
  assert.ok(
    fills < 400,
    `expected batched 4B draws, got ${fills} entropy fills for 200 UUIDs`
  )
})

void test("compiled-direct-v8 stays the default; injected RNG keeps pooled mode", () => {
  assert.equal(getStructuredGenerationMode(), "compiled-direct-v8")
  assert.match(genStructuredGenoID(bigLayout()), UUID_V8_RE)
  const rand = mulberry32(0xab_cd_ef_01)
  configureRandom((buf: Uint8Array): void => {
    for (let i = 0; i < buf.length; i += 1) {
      buf[i] = Math.trunc(rand() * 256)
    }
  })
  try {
    assert.equal(getStructuredGenerationMode(), "single-parent-pooled")
    assert.match(genStructuredGenoID(bigLayout()), UUID_V8_RE)
  } finally {
    configureRandom(nullValue)
    resetSeededState()
  }
  assert.equal(getStructuredGenerationMode(), "compiled-direct-v8")
})
