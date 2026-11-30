// Pareto fix #1: fast hex decode + sort+dedup collision paths agree with Set<string>.
/// <reference types="node" />
import assert from "node:assert/strict"
import { test } from "node:test"

import {
  collisionTest,
  collisionTestBigInt,
  collisionTestSorted,
  uuidToKeyFast,
} from "../../dist/bench-core.js"

const cycle2 = (): (() => string) => {
  let t = 0
  return (): string => {
    t += 1
    return t % 2 === 0
      ? "00000000-0000-8000-8000-000000000000"
      : "11111111-1111-8000-8000-111111111111"
  }
}
void test("uuidToKeyFast decodes without replaceAll/BigInt-string parse", () => {
  assert.equal(
    uuidToKeyFast("00000000-0000-8000-8000-000000000000"),
    2n ** 79n + 2n ** 63n
  )
  assert.equal(
    uuidToKeyFast("ffffffff-ffff-ffff-ffff-ffffffffffff"),
    2n ** 128n - 1n
  )
})
void test("collisionTestBigInt matches collisionTest counts", () => {
  const n = 2000
  assert.equal(collisionTest(cycle2(), n), n - 2)
  assert.equal(collisionTestBigInt(cycle2(), n), n - 2)
})
void test("collisionTestSorted prefilter stays exact on dupes and uniques", () => {
  const n = 2000
  assert.equal(collisionTestSorted(cycle2(), n, { prefilter: true }), n - 2)
  let t = 0
  const unique = (): string => {
    t += 1
    return `${t.toString(16).padStart(8, "0")}-0000-8000-8000-000000000000`
  }
  assert.equal(collisionTestSorted(unique, 5000, { prefilter: true }), 0)
  assert.equal(collisionTestSorted(unique, 5000, { prefilter: 20 }), 0)
})
void test("collisionTestSorted radix agrees with Set on pseudorandom dupes", () => {
  const makeRnd = (): (() => string) => {
    let s = 305_419_896
    return (): string => {
      s = (Math.imul(s, 1_664_525) + 1_013_904_223) % 4_294_967_296
      if (s < 0) {
        s += 4_294_967_296
      }
      const v = (s % 997).toString(16).padStart(8, "0")
      return `${v}-0000-8000-8000-000000000000`
    }
  }
  const n = 3000
  assert.equal(collisionTestSorted(makeRnd(), n), collisionTest(makeRnd(), n))
})
void test("collisionTestSorted matches collisionTest counts", () => {
  const n = 2000
  assert.equal(collisionTestSorted(cycle2(), n), n - 2)
  let t = 0
  const unique = (): string => {
    t += 1
    return `${t.toString(16).padStart(8, "0")}-0000-8000-8000-000000000000`
  }
  assert.equal(collisionTestSorted(unique, 5000), 0)
})
