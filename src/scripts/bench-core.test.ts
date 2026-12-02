// Repeated-trial measurement layer: every trial runs; stats derive from samples.
/// <reference types="node" />
import assert from "node:assert/strict"
import { test } from "node:test"

import { benchRepeated, benchRepeatedAsync } from "../../dist/bench-core.js"

const makeId = (): string => "12345678-1234-8234-9234-123456789abc"
void test("benchRepeated runs warmup plus trials and derives stats from samples", () => {
  let calls = 0
  const s = benchRepeated(
    () => {
      calls += 1
      return makeId()
    },
    2000,
    6,
    2
  )
  assert.equal(calls, 2000 * (2 + 6))
  assert.equal(s.trials, 6)
  assert.equal(s.samples.length, 6)
  const avg = s.samples.reduce((a, b) => a + b, 0) / s.samples.length
  assert.ok(Math.abs(s.mean - avg) <= 1e-9 * Math.max(1, Math.abs(avg)))
  assert.equal(s.min, Math.min(...s.samples))
  assert.equal(s.max, Math.max(...s.samples))
  assert.equal(s.cv, s.mean > 0 ? s.std / s.mean : 0)
  assert.ok(s.mean > 0)
})
void test("benchRepeatedAsync runs every trial and derives stats from samples", async () => {
  let calls = 0
  const s = await benchRepeatedAsync(
    async () => {
      calls += 1
      await Promise.resolve()
      return makeId()
    },
    1000,
    5
  )
  assert.equal(calls, 1000 * 5)
  assert.equal(s.trials, 5)
  assert.equal(s.samples.length, 5)
  const avg = s.samples.reduce((a, b) => a + b, 0) / s.samples.length
  assert.ok(Math.abs(s.mean - avg) <= 1e-9 * Math.max(1, Math.abs(avg)))
  assert.equal(s.min, Math.min(...s.samples))
  assert.equal(s.max, Math.max(...s.samples))
  assert.ok(s.mean > 0)
})
