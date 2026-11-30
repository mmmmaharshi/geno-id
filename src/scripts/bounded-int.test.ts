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

void test("seededBoundedInt matches makeBoundedInt on the same entropy", () => {

  const randA = mulberry32(42)

  const randB = mulberry32(42)

  const viaFactory = seededBoundedInt(randA)

  const viaCore = makeBoundedInt(() => Math.floor(randB() * 4_294_967_296))

  for (const b of [2, 3, 5, 6, 10, 16, 100, 1000]) {

    assert.equal(viaFactory(b), viaCore(b))

  }

})
