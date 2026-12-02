// Significance testing: Welch t-test + Cohen's d for benchmark comparisons.

//

// These verify scripts/significance.ts. They confirm that two generators'

// Repeated-trial samples can be compared for statistical distinguishability

// Instead of eyeballing single-run point estimates.

/// <reference types="node" />

import assert from "node:assert/strict"
import { test } from "node:test"

import type { BenchStats } from "../../dist/bench-core.js"
import { cohensD, compareBench, welchTTest } from "./significance.ts"

const stats = (samples: readonly number[]): BenchStats => {
  const mean = samples.reduce((a, b) => a + b, 0) / samples.length

  let v = 0

  if (samples.length > 1) {
    v = samples.reduce((a, x) => a + (x - mean) ** 2, 0) / (samples.length - 1)
  }

  const std = Math.sqrt(v)

  let cv = 0

  if (mean > 0) {
    cv = std / mean
  }

  return {
    ci95: [mean - std, mean + std],

    cv,

    max: Math.max(...samples),

    mean,

    min: Math.min(...samples),

    n: 1000,

    samples: [...samples],

    std,

    trials: samples.length,
  }
}

void test("welchTTest: identical means give t=0, p=1", () => {
  const r = welchTTest([10, 10, 10, 10, 10, 10], [10, 10, 10, 10, 10, 10])

  assert.ok(Math.abs(r.t) < 1e-9)

  assert.ok(Math.abs(r.p - 1) < 1e-6)
})

void test("welchTTest: clearly separated samples give a small p-value", () => {
  const r = welchTTest([1, 2, 3, 2, 1, 2], [100, 101, 102, 101, 100, 101])

  assert.ok(r.p < 0.01)

  assert.ok(r.p >= 0 && r.p <= 1)
})

void test("welchTTest: overlapping samples give a non-significant p-value", () => {
  const r = welchTTest([10, 11, 9, 10, 12, 8], [10, 9, 11, 10, 8, 12])

  assert.ok(r.p > 0.05)
})

void test("cohensD: sign follows the mean difference and magnitude is large when separated", () => {
  const d = cohensD([1, 2, 3], [10, 11, 12])

  assert.ok(d < 0)

  assert.ok(Math.abs(d) > 1)

  assert.ok(Number.isFinite(d))
})

void test("compareBench reports separation on separated stats, unity on identical stats", () => {
  const separated = compareBench(
    stats([1, 2, 3, 2, 1, 2]),
    stats([100, 101, 102, 101, 100, 101])
  )
  assert.ok(separated.p < 0.01)
  assert.ok(Math.abs(separated.d) > 1)
  assert.ok(separated.p >= 0 && separated.p <= 1)
  assert.ok(Number.isFinite(separated.t))
  assert.ok(Number.isFinite(separated.d))
  const identical = compareBench(
    stats([10, 10, 10, 10, 10, 10]),
    stats([10, 10, 10, 10, 10, 10])
  )
  assert.ok(Math.abs(identical.p - 1) < 1e-6)
})
