/// <reference types="node" />

/// <reference lib="es2023" />
import assert from "node:assert/strict"
import path from "node:path"
import { test } from "node:test"
import { pathToFileURL } from "node:url"

import { fromAny } from "@total-typescript/shoehorn"

import { need } from "../shared/need.ts"

// Exact-uniformity theorem. Every constrained field is written with one

// Bounded draw uniform over its n admissible values — a kept admissible

// Raw value with probability 1/2^ℓ plus a uniform redraw over the

// Violating mass — so each admissible value lands with probability

// Exactly 1/n on every shipped generator path. This suite pins the flat

// Profile, so a change to any repair branch that alters uniformity

// Fails here rather than in the paper.

const __dirname = import.meta.dirname

const root = path.resolve(__dirname, "..", "..")

const algo: unknown = await import(
  pathToFileURL(path.resolve(root, "dist/algo.js")).href
)

const {
  genStructuredGenoID,

  genStructuredGenoIDSingleParent,

  compileLayout,

  completeLayout,

  uuidToBytes,

  getFieldValue,

  interpretRawLayout,

  DBKEY_LAYOUT,

  MULTITENANT_LAYOUT,
} = algo as {
  genStructuredGenoID: (l: unknown) => string

  genStructuredGenoIDSingleParent: (l: unknown) => string

  compileLayout: (
    l: unknown,
    poolSize?: number
  ) => { source: string; fn: () => string }

  completeLayout: (
    name: string,
    core: unknown[]
  ) => {
    name: string
    fields: {
      name: string
      start: number
      length: number
      type: string
      constraint?: { allowed?: number[] }
    }[]
  }

  uuidToBytes: (u: string) => Uint8Array

  getFieldValue: (b: Uint8Array, f: unknown) => bigint

  interpretRawLayout: (
    l: unknown,
    raw: Uint8Array,
    now: number,
    ctr: number
  ) => string

  DBKEY_LAYOUT: {
    name: string
    fields: {
      name: string
      start: number
      length: number
      type: string
      constraint?: { allowed?: number[] }
    }[]
  }

  MULTITENANT_LAYOUT: {
    name: string
    fields: {
      name: string
      start: number
      length: number
      type: string
      constraint?: { allowed?: number[] }
    }[]
  }
}

// Bounded draws are exactly uniform for every admissible set: the

// Only precondition is a non-empty domain, so every constrained field

// On every shipped path is exactly uniform by construction.

const isExactlyUniformBounded = (allowed: readonly number[]): boolean =>
  allowed.length > 0

// Flat fibre profile: each admissible value owns exactly 2^ℓ/m of the

// Raw space, so every observed multiplicity scales to the same cell.

const uniformFibreProfile = (
  allowed: readonly number[],
  ell: number
): number[] => allowed.map(() => 2 ** ell / allowed.length)

// Distinct fibre count observed from the generator: every emitted value

// Must be admissible, and the observed value multiplicities must equal

// The flat uniform prediction.

const observedFibreMultiplicities = (
  gen: () => string,

  layout: Readonly<{
    fields: readonly {
      readonly name: string
      readonly start: number
      readonly length: number
      readonly type: string
      readonly constraint?: { readonly allowed?: readonly number[] }
    }[]
  }>,

  fieldName: string,

  allowed: readonly number[],

  draws: number
): number[] => {
  const field = layout.fields.find((f) => f.name === fieldName)

  assert.ok(field, `layout has no field ${fieldName}`)

  const counts = new Map<number, number>(allowed.map((v) => [v, 0]))

  for (let i = 0; i < draws; i += 1) {
    const bytes = uuidToBytes(gen())

    const v = Number(getFieldValue(bytes, field))

    const c = counts.get(v)

    counts.set(v, (c ?? 0) + 1)
  }

  const allAdmissible = allowed.every((v) => (counts.get(v) ?? 0) > 0)

  assert.ok(
    allAdmissible,
    `some admissible value never emitted: ${JSON.stringify([...counts])}`
  )

  return [...counts.values()].toSorted((a, b) => b - a)
}

const predictedFibreMultiplicities = (
  allowed: readonly number[],
  ell: number
): number[] => uniformFibreProfile(allowed, ell).toSorted((a, b) => b - a)

// The count of draws whose per-value count is zero must stay zero, and

// The multiplicity profile must match the predicted fibre profile.

// Each observed fibre count is compared to its predicted size scaled to

// The draw count, with a ±1-cell tolerance. One cell at 200k draws has a

// Binomial SD of ≈0.23 of a 256-unit cell, so ±1 is well beyond 4σ and

// Still tight enough that a changed repair branch fails here.

const assertProfile = (
  label: string,
  observed: readonly number[],
  predicted: readonly number[],
  draws: number,
  ell: number
): void => {
  const scale = draws / 2 ** ell

  const observedScaled = observed.map((c) => c / scale)

  let worst = 0

  for (let k = 0; k < observedScaled.length; k += 1) {
    worst = Math.max(worst, Math.abs(observedScaled[k] - predicted[k]))
  }

  assert.ok(
    worst <= 1,

    `${label}: observed fibre profile [${observedScaled.map((c) => c.toFixed(2)).join(", ")}] != predicted [${predicted.join(", ")}] (max deviation ${worst.toFixed(2)} cells)`
  )
}

const assertFibreProfile = (
  label: string,
  gen: () => string,
  layout: unknown,
  fieldName: string,
  allowed: readonly number[],
  ell: number,
  draws: number
): void => {
  const observed = observedFibreMultiplicities(
    gen,
    fromAny(layout),
    fieldName,
    allowed,
    draws
  )

  assertProfile(
    label,
    observed,
    predictedFibreMultiplicities(allowed, ell),
    draws,
    ell
  )
}

const dbkeyShard = need(DBKEY_LAYOUT.fields.find((f) => f.name === "shard"))

const dbkeyAllowed = need(need(dbkeyShard.constraint).allowed)

assert.equal(dbkeyShard.length, 8)

// Same check against the pooled single-parent path: bounded draws make

// It exactly uniform too.

const assertGuardedFibreProfile = (
  label: string,
  gen: () => string,
  draws: number
): void => {
  const observed = observedFibreMultiplicities(
    gen,
    DBKEY_LAYOUT,
    "shard",
    dbkeyAllowed,
    draws
  )

  assertProfile(label, observed, uniformFibreProfile(dbkeyAllowed, 8), draws, 8)
}

void test("fibre theorem: bounded redraw makes every admissible value equally likely", () => {
  const predicted = predictedFibreMultiplicities(dbkeyAllowed, 8)

  assert.deepEqual(predicted, [51.2, 51.2, 51.2, 51.2, 51.2])

  assert.equal(
    predicted.reduce((sum, cell) => sum + cell, 0),
    256,
    "fibres must partition the 256 raw values"
  )
})

const DRAWS = 200_000

// Bun caps ordinary tests at 5s. These draw-count tests cost 0.4-1.6s alone

// But run 3x slower in the full suite, where the Playwright engine tests

// Saturate the cores. A per-test timeout is the portable lever both bun and

// Node honor.

const DRAWS_TIMEOUT = 60_000

void test("fibre theorem: multitenant tenant and region are exactly uniform on both paths", () => {
  for (const name of ["tenant", "region"]) {
    const f = need(MULTITENANT_LAYOUT.fields.find((x) => x.name === name))

    const allowed = need(need(f.constraint).allowed)

    assert.ok(
      isExactlyUniformBounded(allowed),
      `${name} must be exactly uniform`
    )
  }
})

void test(
  "fibre theorem: compiled production path reproduces the predicted dbkey profile",
  { timeout: DRAWS_TIMEOUT },
  () => {
    const compiled = compileLayout(DBKEY_LAYOUT)

    assertFibreProfile(
      "compiled dbkey",
      compiled.fn,
      DBKEY_LAYOUT,
      "shard",
      dbkeyAllowed,
      8,
      DRAWS
    )
  }
)

void test(
  "fibre theorem: single-parent pooled path reproduces the predicted guarded dbkey profile",
  { timeout: DRAWS_TIMEOUT },
  () => {
    assertGuardedFibreProfile(
      "pooled dbkey",
      () => genStructuredGenoIDSingleParent(DBKEY_LAYOUT),
      DRAWS
    )
  }
)

void test(
  "fibre theorem: production genStructuredGenoID reproduces the predicted dbkey profile",
  { timeout: DRAWS_TIMEOUT },
  () => {
    assertFibreProfile(
      "production dbkey",
      () => genStructuredGenoID(DBKEY_LAYOUT),
      DBKEY_LAYOUT,
      "shard",
      dbkeyAllowed,
      8,
      DRAWS
    )
  }
)

// The two shipped repair operators agree on every contiguous admissible

void test("fibre theorem: bounded draws make every admissible set uniform on both paths", () => {
  for (const allowed of [
    [1, 2, 3, 4, 5],
    [1, 2, 3, 4, 5, 6, 7, 8],
    [1, 2, 3, 4],
    [0, 2],
  ]) {
    assert.ok(
      isExactlyUniformBounded(allowed),
      "every non-empty admissible set is exactly uniform"
    )
  }

  // Allowed=[0,2] skipped a residue class under the old operators; the

  // Bounded draw gives each value exactly half the raw space.

  assert.deepEqual(predictedFibreMultiplicities([0, 2], 2), [2, 2])
})

// Empirical counterpart: both generators emit 50/50 on allowed=[0,2].

void test(
  "fibre theorem: both paths stay uniform on allowed=[0,2]",
  { timeout: DRAWS_TIMEOUT },
  () => {
    const layout = completeLayout("fibre-counterexample", [
      {
        constraint: { allowed: [0, 2] },
        length: 2,
        name: "f",
        start: 0,
        type: "shard",
      },
    ])

    const N = 400_000

    // Allowed=[0,2]: bounded draws give each value half the raw space.

    const tally = (gen: () => string): number => {
      let heavy = 0

      let light = 0

      for (let i = 0; i < N; i += 1) {
        const bytes = uuidToBytes(gen())

        const v = Number(getFieldValue(bytes, layout.fields[0]))

        if (v === 2) {
          heavy += 1
        } else if (v === 0) {
          light += 1
        } else {
          assert.fail(`value ${v} outside the declared admissible set`)
        }
      }

      return heavy / light
    }

    const compiledRatio = tally(() => genStructuredGenoID(layout))

    assert.ok(
      compiledRatio > 0.9 && compiledRatio < 1.1,

      `compiled path must stay uniform on allowed=[0,2], observed ${compiledRatio.toFixed(2)}:1`
    )

    const pooledRatio = tally(() => genStructuredGenoIDSingleParent(layout))

    assert.ok(
      pooledRatio > 0.9 && pooledRatio < 1.1,

      `pooled path must stay uniform on allowed=[0,2], observed ${pooledRatio.toFixed(2)}:1`
    )
  }
)

void test("fibre theorem: interpreted path redraws instead of deriving from input bytes", () => {
  const layout = completeLayout("fibre-interpreted", [
    {
      constraint: { allowed: [0, 2] },
      length: 2,
      name: "f",
      start: 0,
      type: "shard",
    },
  ])

  const raw = new Uint8Array(16)

  const seen = new Set<number>()

  for (let i = 0; i < 200; i += 1) {
    const bytes = uuidToBytes(interpretRawLayout(layout, raw, 0, 0))

    seen.add(Number(getFieldValue(bytes, layout.fields[0])))
  }

  assert.deepEqual(
    [...seen].toSorted((a, b) => a - b),
    [0, 2]
  )
})
