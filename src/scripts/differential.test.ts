/// <reference types="node" />

import assert from "node:assert/strict"
import path from "node:path"
import { test } from "node:test"
import { pathToFileURL } from "node:url"

import type { CompiledRawLayout, V8Field, V8Layout } from "../../dist/algo.js"
import { andBits } from "../shared/bitwise.ts"
import { mulberry32 } from "./shared/seeded.ts"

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

const root = path.resolve(import.meta.dirname, "..", "..")

const algo: unknown = await import(
  pathToFileURL(path.resolve(root, "dist/algo.js")).href
)

const {
  compileRawLayout,
  interpretRawLayout,
  getFieldValue,
  uuidToBytes,
  DBKEY_LAYOUT,
  MULTITENANT_LAYOUT,
  EVENTSOURCING_LAYOUT,
} = algo as {
  compileRawLayout: (l: Readonly<V8Layout>) => CompiledRawLayout

  interpretRawLayout: (
    l: Readonly<V8Layout>,
    raw: Readonly<Uint8Array>,
    now: number,
    ctr: number
  ) => string

  getFieldValue: (b: Readonly<Uint8Array>, f: ReadonlyV8Field) => bigint

  uuidToBytes: (u: string) => Uint8Array

  DBKEY_LAYOUT: V8Layout

  MULTITENANT_LAYOUT: V8Layout

  EVENTSOURCING_LAYOUT: V8Layout
}

const V8_RE =
  /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/u

const rawBytes = (v: readonly number[]): Uint8Array => {
  const b = new Uint8Array(16)

  for (let i = 0; i < Math.min(v.length, 16); i += 1) {
    b[i] = v[i]
  }

  return b
}

const rawRand = mulberry32(0x12_34_56_78)

const generateRaw = (): Uint8Array => {
  const b = new Uint8Array(16)

  for (let i = 0; i < 16; i += 1) {
    b[i] = Math.trunc(rawRand() * 256)
  }

  return b
}

const EDGE_CASES: Uint8Array[] = [
  rawBytes([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),

  rawBytes([
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255,
  ]),

  rawBytes([0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),

  rawBytes([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),

  rawBytes([
    0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f, 0x0f,
    0x0f, 0x0f, 0x0f, 0x0f,
  ]),

  rawBytes([0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),

  rawBytes([0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),

  rawBytes([
    0x00, 0xff, 0x00, 0xff, 0x00, 0xff, 0x00, 0xff, 0x00, 0xff, 0x00, 0xff,
    0x00, 0xff, 0x00, 0xff,
  ]),

  rawBytes([
    0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55,
    0x55, 0x55, 0x55, 0x55,
  ]),

  rawBytes([
    0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa,
    0xaa, 0xaa, 0xaa, 0xaa,
  ]),
]

const assertRawOutputValid = (
  name: string,
  uuid: string,
  ctx: TestCtx,
  constraints: LayoutCfg["constraints"]
): void => {
  assert.match(uuid, V8_RE)

  const b = uuidToBytes(uuid)

  assert.equal(andBits(b[6], 0xf0), 0x80)
  assert.equal(andBits(b[8], 0xc0), 0x80)

  for (const { field: fname, check } of constraints) {
    const v = Number(getFieldValue(b, ctx.fieldMap[fname]))

    assert.ok(check(v), `${name}: field ${fname}=${v} violates constraint`)
  }
}

interface LayoutCfg {
  name: string

  layout: V8Layout

  constraints: { field: string; check: (v: number) => boolean }[]
}

const LAYOUTS: LayoutCfg[] = [
  {
    constraints: [
      { check: (v: number) => v >= 1 && v <= 5, field: "shard" },

      { check: (v: number) => v >= 0 && v <= 65_535, field: "counter" },
    ],

    layout: DBKEY_LAYOUT,

    name: "dbkey",
  },

  {
    constraints: [
      { check: (v: number) => v >= 1 && v <= 8, field: "tenant" },

      { check: (v: number) => v >= 1 && v <= 4, field: "region" },
    ],

    layout: MULTITENANT_LAYOUT,

    name: "multitenant",
  },

  {
    constraints: [{ check: (_v: number) => true, field: "seq" }],

    layout: EVENTSOURCING_LAYOUT,

    name: "eventsourcing",
  },
]

interface TestCtx {
  rawLayout: CompiledRawLayout

  fieldMap: Record<string, V8Field>

  tsField: V8Field | undefined

  ctrFields: V8Field[]
}

const makeCtx = (layout: Readonly<V8Layout>): TestCtx => {
  const rawLayout = compileRawLayout(layout)

  const fieldMap: Record<string, V8Field> = {}

  for (const f of layout.fields) {
    fieldMap[f.name] = f
  }

  const tsField = layout.fields.find(
    (f) => f.type === "timestamp-ms" || f.type === "timestamp-us"
  )

  const ctrFields = layout.fields.filter((f) => f.type === "counter")

  return { ctrFields, fieldMap, rawLayout, tsField }
}

const pendingTests: Promise<void>[] = []

for (const lt of LAYOUTS) {
  const ctx = makeCtx(lt.layout)

  const FIXED_TS = 1_700_000_000_000

  const differential =
    test(`${lt.name}: differential — both paths agree on validity and coverage`, () => {
      const raws: Uint8Array[] = []

      for (let i = 0; i < 100_000; i += 1) {
        raws.push(generateRaw())
      }

      const allowedFields = Object.values(ctx.fieldMap).filter(
        (f) =>
          f.constraint?.allowed !== undefined &&
          (f.constraint.allowed?.length ?? 0) <= 8
      )

      const compiledSeen = new Map<string, Set<number>>()
      const interpretedSeen = new Map<string, Set<number>>()

      for (const f of allowedFields) {
        compiledSeen.set(f.name, new Set())
        interpretedSeen.set(f.name, new Set())
      }

      for (let i = 0; i < raws.length; i += 1) {
        const raw = raws[i]

        const compiled = ctx.rawLayout.fn(new Uint8Array(raw), FIXED_TS, i)

        assertRawOutputValid(lt.name, compiled, ctx, lt.constraints)

        const interpreted = interpretRawLayout(lt.layout, raw, FIXED_TS, i)

        assertRawOutputValid(lt.name, interpreted, ctx, lt.constraints)

        const compiledBytes = uuidToBytes(compiled)
        const interpretedBytes = uuidToBytes(interpreted)

        for (const f of allowedFields) {
          compiledSeen.get(f.name)?.add(Number(getFieldValue(compiledBytes, f)))
          interpretedSeen
            .get(f.name)
            ?.add(Number(getFieldValue(interpretedBytes, f)))
        }
      }

      for (const f of allowedFields) {
        const expected = [...(f.constraint?.allowed ?? [])].toSorted(
          (a, b) => a - b
        )
        const compiledCovered = [...(compiledSeen.get(f.name) ?? [])].toSorted(
          (a, b) => a - b
        )
        const interpretedCovered = [
          ...(interpretedSeen.get(f.name) ?? []),
        ].toSorted((a, b) => a - b)

        assert.deepEqual(
          compiledCovered,
          expected,
          `${lt.name}: compiled path must cover every admissible ${f.name}`
        )
        assert.deepEqual(
          interpretedCovered,
          expected,
          `${lt.name}: interpreted path must cover every admissible ${f.name}`
        )
      }
    })

  const edgeCases = test(`${lt.name}: differential — edge cases`, () => {
    for (const raw of EDGE_CASES) {
      assertRawOutputValid(
        lt.name,
        ctx.rawLayout.fn(new Uint8Array(raw), FIXED_TS, 0),
        ctx,
        lt.constraints
      )

      assertRawOutputValid(
        lt.name,
        interpretRawLayout(lt.layout, raw, FIXED_TS, 0),
        ctx,
        lt.constraints
      )
    }
  })

  const properties =
    test(`${lt.name}: property — valid format + constraints`, () => {
      const raws: Uint8Array[] = []

      for (let i = 0; i < 10_000; i += 1) {
        raws.push(generateRaw())
      }

      for (let i = 0; i < raws.length; i += 1) {
        const uuid = ctx.rawLayout.fn(new Uint8Array(raws[i]), FIXED_TS, i)

        if (!V8_RE.test(uuid)) {
          throw new Error(`${lt.name}: invalid format`)
        }

        const b = uuidToBytes(uuid)

        if (andBits(b[6], 0xf0) !== 0x80) {
          throw new Error(`${lt.name}: version nibble wrong`)
        }

        if (andBits(b[8], 0xc0) !== 0x80) {
          throw new Error(`${lt.name}: variant bits wrong`)
        }

        for (const { field: fname, check } of lt.constraints) {
          const v = Number(getFieldValue(b, ctx.fieldMap[fname]))

          if (!check(v)) {
            throw new Error(
              `${lt.name}: field ${fname}=${v} violates constraint`
            )
          }
        }
      }
    })

  const deterministic =
    test(`${lt.name}: repeated calls stay admissible`, () => {
      const raw = generateRaw()

      for (let i = 0; i < 10; i += 1) {
        assertRawOutputValid(
          lt.name,
          ctx.rawLayout.fn(new Uint8Array(raw), FIXED_TS, 0),
          ctx,
          lt.constraints
        )
      }
    })

  pendingTests.push(differential, edgeCases, properties, deterministic)
}

await Promise.all(pendingTests)
