// Pareto fix #1: fast hex decode + sort+dedup collision paths agree with Set<string>.
/// <reference types="node" />
import assert from "node:assert/strict"
import { test } from "node:test"

import { need } from "../shared/need.ts"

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

const feedIds = (ids: readonly string[]): (() => string) => {

  let i = 0

  return (): string => {

    const id = need(ids[i])

    i += 1

    return id

  }

}

const referenceDupes = (ids: readonly string[]): number => {

  const compareKeys = (a: bigint, b: bigint): number => {

    if (a < b) {

      return -1

    }

    if (a > b) {

      return 1

    }

    return 0

  }

  const keys: bigint[] = ids.map((id) => uuidToKeyFast(id)).toSorted(compareKeys)

  let dupes = 0

  for (let i = 1; i < keys.length; i += 1) {

    if (keys[i] === keys[i - 1]) {

      dupes += 1

    }

  }

  return dupes

}

const SORT_OPTS = [

  undefined,

  { prefilter: true },

  { prefilter: 20 },

  { prefilter: 4 },

] as const

void test("collisionTestSorted matches a comparator sort on dup-heavy input", () => {

  const ids = Array.from(

    { length: 5000 },

    (_, i) => `${(i % 5).toString(16).padStart(8, "0")}-1111-8000-8000-000000000000`

  )

  const ref = referenceDupes(ids)

  assert.equal(ref, 4995)

  for (const opts of SORT_OPTS) {

    assert.equal(collisionTestSorted(feedIds(ids), ids.length, opts), ref)

  }

})

void test("collisionTestSorted matches a comparator sort on adversarial input", () => {

  const ids: string[] = []

  for (let i = 0; i < 300; i += 1) {

    ids.push(

      "00000000-0000-8000-8000-000000000000",

      "ffffffff-ffff-bfff-bfff-ffffffffffff"

    )

  }

  for (let i = 0; i < 400; i += 1) {

    ids.push(`${(i % 7).toString(16).padStart(8, "0")}-2222-8000-8000-000000000001`)

  }

  for (let i = 199; i >= 0; i -= 1) {

    ids.push(`${i.toString(16).padStart(8, "0")}-0000-8000-8000-000000000000`)

  }

  for (let i = 0; i < 200; i += 1) {

    const lo = i % 2 === 0 ? "ffffffff" : "00000000"

    ids.push(`aaaaaaaa-aaaa-8aaa-aaaa-${lo}${(i % 13).toString(16).padStart(4, "0")}`)

  }

  const ref = referenceDupes(ids)

  for (const opts of SORT_OPTS) {

    assert.equal(collisionTestSorted(feedIds(ids), ids.length, opts), ref)

  }

})

void test("collisionTestSorted handles empty and singleton inputs", () => {

  assert.equal(collisionTestSorted(feedIds([]), 0), 0)

  assert.equal(

    collisionTestSorted(

      feedIds(["00000000-0000-8000-8000-000000000000"]),

      1,

      { prefilter: true }

    ),

    0

  )

})
