/// <reference types="node" />

import assert from "node:assert/strict"
import { test } from "node:test"

import { makeBoundedInt } from "../shared/bounded-int.ts"
import { seededBoundedInt } from "./shared/export-bits.ts"
import { mulberry32 } from "./shared/seeded.ts"

void test("makeBoundedInt rejects bad bounds and pins bound 1", () => {
  const draw = makeBoundedInt(() => 0)

  assert.equal(draw(1), 0)

  assert.throws(() => draw(0), /bad bound/u)

  assert.throws(() => draw(1.5), /bad bound/u)
})

void test("makeBoundedInt draws from the entropy source with rejection", () => {
  const seq = [0, 1, 2, 3]

  let i = 0

  const draw = makeBoundedInt(() => {
    const v = seq[i % seq.length] ?? 0

    i += 1

    return v
  })

  assert.deepEqual([draw(4), draw(4), draw(4), draw(4)], [0, 1, 2, 3])
})

void test("seededBoundedInt applies textbook rejection to the seeded stream", () => {
  const rand = mulberry32(7)
  const seen: number[] = []
  const tap = (): number => {
    const v = rand()
    seen.push(v)
    return v
  }
  const bound = 10
  const got = seededBoundedInt(tap)(bound)
  assert.ok(got >= 0 && got < bound)
  const toWord = (u: number): number => Math.floor(u * 4_294_967_296)
  const limit = Math.floor(4_294_967_296 / bound) * bound
  const accepted = seen.map(toWord).find((w) => w < limit)!
  assert.equal(got, accepted % bound)
})
void test("seededBoundedInt is deterministic per seed and bounded for all bounds", () => {
  for (const bound of [2, 3, 5, 6, 10, 16, 100, 1000]) {
    const a = seededBoundedInt(mulberry32(42))
    const b = seededBoundedInt(mulberry32(42))
    const drawsA = Array.from({ length: 50 }, () => a(bound))
    const drawsB = Array.from({ length: 50 }, () => b(bound))
    assert.deepEqual(drawsA, drawsB)
    for (const v of drawsA) {
      assert.ok(v >= 0 && v < bound)
    }
  }
})
