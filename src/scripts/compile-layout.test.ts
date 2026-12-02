import assert from "node:assert/strict"
import path from "node:path"
import { test } from "node:test"
import { pathToFileURL } from "node:url"

import { fromAny } from "@total-typescript/shoehorn"

import type { V8Field } from "../../dist/algo.js"
/// <reference types="node" />
import { andBits } from "../shared/bitwise.ts"
import { need } from "../shared/need.ts"

const nullValue: null = JSON.parse("null") as null

interface ReadonlyV8Field {
  readonly name: string

  readonly start: number

  readonly length: number

  readonly type: V8Field["type"]

  readonly value?: number

  readonly constraint?: {
    readonly allowed?: readonly number[]

    readonly min?: number

    readonly max?: number

    readonly monotonic?: boolean
  }
}

interface ReadonlyV8Layout {
  readonly name: string

  readonly fields: readonly ReadonlyV8Field[]
}

const __dirname = import.meta.dirname

const root = path.resolve(__dirname, "..", "..")

const algo: unknown = await import(
  pathToFileURL(path.resolve(root, "dist/algo.js")).href
)

const algoTyped = algo as {
  compileLayout: (
    l: ReadonlyV8Layout,
    poolSize?: number
  ) => { source: string; fn: () => string }

  getFieldValue: (b: Readonly<Uint8Array>, f: ReadonlyV8Field) => bigint

  uuidToBytes: (u: string) => Uint8Array

  DBKEY_LAYOUT: ReadonlyV8Layout

  MULTITENANT_LAYOUT: ReadonlyV8Layout

  EVENTSOURCING_LAYOUT: ReadonlyV8Layout

  createSeededRandom: (s0: number, s1: number) => (buf: Uint8Array) => void

  configureRandom: (fn: ((buf: Uint8Array) => void) | null) => void

  resetSeededState: () => void
}

const {
  compileLayout,

  getFieldValue,

  uuidToBytes,

  DBKEY_LAYOUT,

  MULTITENANT_LAYOUT,

  EVENTSOURCING_LAYOUT,

  createSeededRandom,

  configureRandom,

  resetSeededState,
} = algoTyped

const layouts: [string, ReadonlyV8Layout][] = [
  ["dbkey", DBKEY_LAYOUT],

  ["multitenant", MULTITENANT_LAYOUT],

  ["eventsourcing", EVENTSOURCING_LAYOUT],
]

void test("compileLayout produces valid UUID v8 format for all layouts", () => {
  for (const [name, layout] of layouts) {
    const compiled = compileLayout(layout)

    const uuid = compiled.fn()

    assert.equal(
      uuid.length,
      36,
      `${name}: expected 36-char UUID, got "${uuid}"`
    )

    assert.match(
      uuid,

      /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/u,

      `${name}: invalid v8 format: "${uuid}"`
    )
  }
})

void test("compileLayout dbkey: timestamp field is recent", () => {
  const compiled = compileLayout(DBKEY_LAYOUT)

  const uuid = compiled.fn()

  const b = uuidToBytes(uuid)

  const tsField = need(DBKEY_LAYOUT.fields.find((f) => f.name === "timestamp"))

  const ts = getFieldValue(b, tsField)

  const now = BigInt(Date.now())

  const diff = Number(now - ts)

  assert.ok(diff >= 0 && diff < 5000, `timestamp diff ${diff}ms too large`)
})

void test("compileLayout dbkey: shard constraint [1..5] enforced", () => {
  const compiled = compileLayout(DBKEY_LAYOUT)

  for (let i = 0; i < 200; i += 1) {
    const uuid = compiled.fn()

    const b = uuidToBytes(uuid)

    const shardField = need(DBKEY_LAYOUT.fields.find((f) => f.name === "shard"))

    const shard = Number(getFieldValue(b, shardField))

    assert.ok(
      shard >= 1 && shard <= 5,
      `shard ${shard} out of [1,5] for "${uuid}"`
    )
  }
})

void test("compileLayout multitenant: tenant [1..8] + region [1..4] enforced", () => {
  const compiled = compileLayout(MULTITENANT_LAYOUT)

  const tField = need(
    MULTITENANT_LAYOUT.fields.find((f) => f.name === "tenant")
  )

  const rField = need(
    MULTITENANT_LAYOUT.fields.find((f) => f.name === "region")
  )

  for (let i = 0; i < 200; i += 1) {
    const uuid = compiled.fn()

    const b = uuidToBytes(uuid)

    const tenant = Number(getFieldValue(b, tField))

    const region = Number(getFieldValue(b, rField))

    assert.ok(
      tenant >= 1 && tenant <= 8,
      `tenant ${tenant} out of [1,8] for "${uuid}"`
    )

    assert.ok(
      region >= 1 && region <= 4,
      `region ${region} out of [1,4] for "${uuid}"`
    )
  }
})

void test("compileLayout eventsourcing: stream is non-zero", () => {
  const compiled = compileLayout(EVENTSOURCING_LAYOUT)

  const sField = need(
    EVENTSOURCING_LAYOUT.fields.find((f) => f.name === "stream")
  )

  for (let i = 0; i < 100; i += 1) {
    const uuid = compiled.fn()

    const b = uuidToBytes(uuid)

    const stream = Number(getFieldValue(b, sField))

    assert.ok(stream > 0, `stream ${stream} should be > 0`)
  }
})

void test("compileLayout dbkey: counter monotonicity within generation batch", () => {
  const compiled = compileLayout(DBKEY_LAYOUT)

  const ctrField = need(DBKEY_LAYOUT.fields.find((f) => f.name === "counter"))

  let prev = -1

  for (let i = 0; i < 500; i += 1) {
    const uuid = compiled.fn()

    const b = uuidToBytes(uuid)

    const ctr = Number(getFieldValue(b, ctrField))

    assert.ok(
      ctr > prev || (ctr === 0 && prev === 0xff_ff),

      `counter regressed: ${prev} → ${ctr} at call ${i}`
    )

    prev = ctr
  }
})

void test("compileLayout applies deterministic CSPRNG bytes to every declared field", () => {
  const shardField = need(DBKEY_LAYOUT.fields.find((f) => f.name === "shard"))

  const timestampField = need(
    DBKEY_LAYOUT.fields.find((f) => f.name === "timestamp")
  )

  const fixedTime = 1_700_000_000_000

  const originalNow = Date.now

  const deterministicBytes = new Uint8Array(16)

  crypto.getRandomValues(deterministicBytes)

  const fill = (buf: Uint8Array): void => {
    buf.set(deterministicBytes.subarray(0, buf.length))
  }

  try {
    Date.now = (): number => fixedTime

    configureRandom(fill)

    const first = compileLayout(DBKEY_LAYOUT).fn()

    const firstBytes = uuidToBytes(first)

    assert.equal(Number(getFieldValue(firstBytes, timestampField)), fixedTime)

    assert.ok(
      [1, 2, 3, 4, 5].includes(Number(getFieldValue(firstBytes, shardField)))
    )

    resetSeededState()

    configureRandom(fill)

    assert.equal(compileLayout(DBKEY_LAYOUT).fn(), first)
  } finally {
    Date.now = originalNow

    configureRandom(nullValue)

    resetSeededState()
  }
})

void test("compileLayout honors every structured constraint on the compiled path", () => {
  for (const [name, layout] of layouts) {
    const run = compileLayout(layout).fn
    for (let i = 0; i < 25; i += 1) {
      const bytes = uuidToBytes(run())
      for (const field of layout.fields) {
        if (field.type === "random") {
          continue
        }
        const v = Number(getFieldValue(bytes, field))
        if (field.constraint?.allowed) {
          assert.ok(
            field.constraint.allowed.includes(v),
            `${name}.${field.name}=${v} not allowed`
          )
        }
        if (field.constraint?.min !== undefined) {
          assert.ok(
            v >= field.constraint.min,
            `${name}.${field.name}=${v} below min`
          )
        }
        if (field.constraint?.max !== undefined) {
          assert.ok(
            v <= field.constraint.max,
            `${name}.${field.name}=${v} above max`
          )
        }
      }
    }
  }
  assert.match(
    compileLayout(DBKEY_LAYOUT, Number.NaN).fn(),
    /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/u
  )
  assert.throws(() => compileLayout(DBKEY_LAYOUT, 1.5), RangeError)
})

void test("configureRandom rejects a non-function CSPRNG instead of emitting IDs", () => {
  assert.throws(
    () => {
      configureRandom(fromAny<(buf: Uint8Array) => void, unknown>(123))
    },

    TypeError
  )
})

void test("compileLayout deterministic: same seed produces same output", () => {
  const layout = DBKEY_LAYOUT

  const runA = compileLayout(layout).fn

  const runB = compileLayout(layout).fn

  const shardField = need(layout.fields.find((f) => f.name === "shard"))

  const counterField = need(layout.fields.find((f) => f.name === "counter"))

  const timestampField = need(layout.fields.find((f) => f.name === "timestamp"))

  const wallStart = Date.now()

  const idsA: string[] = []

  try {
    configureRandom(createSeededRandom(0xde_ad, 0xbe_ef))

    for (let i = 0; i < 100; i += 1) {
      idsA.push(runA())
    }

    for (const uuid of idsA) {
      assert.match(
        uuid,
        /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/u
      )

      const bytes = uuidToBytes(uuid)

      const shard = Number(getFieldValue(bytes, shardField))

      assert.ok(shard >= 1 && shard <= 5, `shard ${shard} out of range`)
    }

    configureRandom(createSeededRandom(0xde_ad, 0xbe_ef))

    for (let i = 0; i < 100; i += 1) {
      const bytesA = uuidToBytes(idsA[i])

      const bytesB = uuidToBytes(runB())

      const timestampA = Number(getFieldValue(bytesA, timestampField))

      const timestampB = Number(getFieldValue(bytesB, timestampField))

      const wallMs = Date.now() - wallStart

      assert.ok(
        Math.abs(timestampA - timestampB) <= wallMs + 1000,

        `timestamp diff ${Math.abs(timestampA - timestampB)}ms > elapsed ${wallMs}ms + 1000ms`
      )

      assert.equal(
        Number(getFieldValue(bytesA, shardField)),
        Number(getFieldValue(bytesB, shardField))
      )

      assert.equal(
        Number(getFieldValue(bytesA, counterField)),
        Number(getFieldValue(bytesB, counterField))
      )

      for (let byte = 6; byte < 16; byte += 1) {
        if (byte === 6) {
          assert.equal(andBits(bytesA[byte], 0x0f), andBits(bytesB[byte], 0x0f))
        } else if (byte === 8) {
          assert.equal(andBits(bytesA[byte], 0x3f), andBits(bytesB[byte], 0x3f))
        } else {
          assert.equal(bytesA[byte], bytesB[byte])
        }
      }
    }
  } finally {
    configureRandom(nullValue)
  }
})
