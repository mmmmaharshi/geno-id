import assert from "node:assert/strict"
import path from "node:path"
import { test } from "node:test"
import { pathToFileURL } from "node:url"

import type { V8Layout } from "../../dist/algo.js"
import { need } from "../shared/need.ts"
import {
  genSeededStructured,
  resolveStructuredGen,
  seededBoundedInt,
} from "./shared/export-bits.ts"
import { fillSeededBytes, mulberry32 } from "./shared/seeded.ts"
import {
  FROZEN_LAYOUTS,
  FROZEN_SAMPLE_PLAN,
  FROZEN_SUITES,
  SEEDED_STREAM_SEEDS,
  UNSEEDED_ARM_LABEL,
  buildArmPlan,
} from "./stats-evidence-core.ts"

const root = path.resolve(import.meta.dirname, "..", "..")

const algo = (await import(
  pathToFileURL(path.resolve(root, "dist", "algo.js")).href
)) as {
  DBKEY_LAYOUT: V8Layout
}

const { DBKEY_LAYOUT } = algo

void test("FROZEN_SAMPLE_PLAN shares one bit rule across all structured layouts", () => {
  for (const suite of FROZEN_SUITES) {
    const perLayout = FROZEN_LAYOUTS.map(
      (layout) => FROZEN_SAMPLE_PLAN[layout][suite]
    )

    for (const bits of perLayout) {
      assert.equal(bits, perLayout[0])
    }
  }
})

void test("FROZEN_SAMPLE_PLAN records positive integer bits per layout per suite", () => {
  for (const layout of FROZEN_LAYOUTS) {
    for (const suite of FROZEN_SUITES) {
      const bits = FROZEN_SAMPLE_PLAN[layout][suite]

      assert.ok(Number.isInteger(bits) && bits > 0)
    }
  }
})

void test("SEEDED_STREAM_SEEDS freezes one distinct u32 per stream", () => {
  assert.equal(SEEDED_STREAM_SEEDS.length, 100)

  for (const seed of SEEDED_STREAM_SEEDS) {
    assert.ok(Number.isInteger(seed) && seed >= 0 && seed < 4_294_967_296)
  }

  assert.equal(new Set(SEEDED_STREAM_SEEDS).size, SEEDED_STREAM_SEEDS.length)
})

void test("mulberry32 matches the canonical vectors", () => {
  const zero = mulberry32(0)

  assert.deepEqual(
    Array.from({ length: 5 }, () => zero()),
    [
      0.26642920868471265, 0.0003297457005828619, 0.2232720274478197,
      0.1462021479383111, 0.46732782293111086,
    ]
  )

  const first = mulberry32(608_135_816)

  assert.deepEqual(
    Array.from({ length: 5 }, () => first()),
    [
      0.8176005510613322, 0.30671360599808395, 0.8432999788783491,
      0.6094798652920872, 0.4806093310471624,
    ]
  )
})

void test("mulberry32 repeats the same sequence per seed", () => {
  const first = mulberry32(SEEDED_STREAM_SEEDS[0])

  const second = mulberry32(SEEDED_STREAM_SEEDS[0])

  const other = mulberry32(SEEDED_STREAM_SEEDS[1])

  const a = Array.from({ length: 8 }, () => first())

  const b = Array.from({ length: 8 }, () => second())

  const c = Array.from({ length: 8 }, () => other())

  assert.deepEqual(a, b)

  assert.notDeepEqual(a, c)
})

void test("fillSeededBytes repeats the same bytes per seed", () => {
  const a = fillSeededBytes(SEEDED_STREAM_SEEDS[2], 64)

  const b = fillSeededBytes(SEEDED_STREAM_SEEDS[2], 64)

  const c = fillSeededBytes(SEEDED_STREAM_SEEDS[3], 64)

  assert.deepEqual([...a], [...b])

  assert.notDeepEqual([...a], [...c])
})

void test("genSeededStructured repeats the same UUIDs per seed", () => {
  const first = genSeededStructured(DBKEY_LAYOUT, SEEDED_STREAM_SEEDS[0])

  const second = genSeededStructured(DBKEY_LAYOUT, SEEDED_STREAM_SEEDS[0])

  const a = [first(), first(), first()]

  const b = [second(), second(), second()]

  assert.deepEqual(a, b)
})

void test("genSeededStructured diverges across seeds with v8 version bits", () => {
  const first = genSeededStructured(DBKEY_LAYOUT, SEEDED_STREAM_SEEDS[0])

  const other = genSeededStructured(DBKEY_LAYOUT, SEEDED_STREAM_SEEDS[1])

  const a = [first(), first(), first()]

  const b = [other(), other(), other()]

  assert.notDeepEqual(a, b)

  for (const uuid of [...a, ...b]) {
    assert.equal(uuid[14], "8")
  }
})

void test("genSeededStructured ignores global CSPRNG state, repair nibbles included", () => {
  const burn = new Uint8Array(1024)

  const first = genSeededStructured(DBKEY_LAYOUT, SEEDED_STREAM_SEEDS[4])

  const a = [first(), first(), first(), first(), first()]

  crypto.getRandomValues(burn)

  const second = genSeededStructured(DBKEY_LAYOUT, SEEDED_STREAM_SEEDS[4])

  const b = [second(), second(), second(), second(), second()]

  assert.deepEqual(a, b)
})

void test("seededBoundedInt rejects bad bounds and pins bound 1", () => {
  const next = seededBoundedInt(mulberry32(1))

  assert.equal(next(1), 0)

  assert.throws(() => next(0), /bad bound/u)
})

void test("resolveStructuredGen labels seeded and unseeded arms", () => {
  const unseeded = resolveStructuredGen(
    () => "fixed",
    DBKEY_LAYOUT,
    Number.NaN,
    UNSEEDED_ARM_LABEL
  )

  assert.equal(unseeded.label, "arm=" + UNSEEDED_ARM_LABEL)

  assert.equal(unseeded.gen(), "fixed")

  const seeded = resolveStructuredGen(
    () => "fixed",
    DBKEY_LAYOUT,
    SEEDED_STREAM_SEEDS[0],
    UNSEEDED_ARM_LABEL
  )

  assert.equal(seeded.label, "seeded seed=" + String(SEEDED_STREAM_SEEDS[0]))
})

void test("buildArmPlan keeps one labeled unseeded OS arm beside seeded arms", () => {
  const arms = buildArmPlan()

  assert.equal(arms.length, SEEDED_STREAM_SEEDS.length + 1)

  const unseeded = arms.filter((arm) => arm.source === "os-csprng")

  assert.equal(unseeded.length, 1)

  assert.equal(need(unseeded[0]).arm, UNSEEDED_ARM_LABEL)

  assert.equal(need(unseeded[0]).seed, null)

  const seeded = arms.filter((arm) => arm.source === "seeded-prng")

  assert.deepEqual(
    seeded.map((arm) => arm.seed),
    [...SEEDED_STREAM_SEEDS]
  )

  assert.equal(new Set(arms.map((arm) => arm.arm)).size, arms.length)
})
