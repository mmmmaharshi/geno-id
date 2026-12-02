import assert from "node:assert/strict"
import path from "node:path"
import { test } from "node:test"
import { pathToFileURL } from "node:url"

import type { V8Layout } from "../../dist/algo.js"
import { andBits, shiftLeftBits, shiftRightBits } from "../shared/bitwise.ts"
import { need } from "../shared/need.ts"
import { BitWriter, writeUuidRandomBits } from "./dieharder-common.ts"
import { freeBitsOfBytes } from "./export-rank-scan.ts"
import {
  HEX_STARTS,
  STANDARD_FREE_MASK,
  hexVal,
  uuidToFreeBits,
} from "./shared/export-bits.ts"

const uuidToFreeBitsOld = (uuid: string): string => {
  let bits = ""
  for (let i = 0; i < 16; i += 1) {
    const idx = HEX_STARTS[i]
    const hi = hexVal(need(uuid.codePointAt(idx)))
    const lo = hexVal(need(uuid.codePointAt(idx + 1)))
    const free = andBits(hi * 16 + lo, STANDARD_FREE_MASK[i])
    for (let b = 0; b < 8; b += 1) {
      if (andBits(STANDARD_FREE_MASK[i], shiftLeftBits(1, b))) {
        let bit = "0"
        if (andBits(shiftRightBits(free, b), 1)) {
          bit = "1"
        }
        bits += bit
      }
    }
  }
  return bits
}

const freeBitsOfBytesOld = (b: Uint8Array, size: number): string => {
  let s = ""
  const lim = Math.min(size, 16)
  for (let j = 0; j < lim; j += 1) {
    s += need(b[j]).toString(2).padStart(8, "0")
  }
  const chars = s.match(/./gu) ?? []
  for (const idx of [48, 49, 50, 51, 64, 65]) {
    if (idx < chars.length) {
      chars[idx] = ""
    }
  }
  return chars.join("")
}

const FIXED_UUIDS = [
  "123e4567-e89b-82d3-a456-426614174000",
  "ffffffff-ffff-8fff-bfff-ffffffffffff",
  "00000000-0000-8000-8000-000000000000",
]

void test("uuidToFreeBits: byte-identical to naive concat", () => {
  for (const uuid of FIXED_UUIDS) {
    assert.equal(uuidToFreeBits(uuid), uuidToFreeBitsOld(uuid))
  }
  assert.equal(uuidToFreeBits(FIXED_UUIDS[0]).length, 122)
})

const FIXED_BYTES = [
  Uint8Array.from({ length: 16 }, (_, i) => (i * 37 + 11) % 256),
  new Uint8Array(16).fill(0xff),
  new Uint8Array(16).fill(0x00),
]

void test("freeBitsOfBytes: byte-identical to regex strip", () => {
  for (const b of FIXED_BYTES) {
    for (const size of [5, 6, 7, 9, 16, 20, 34]) {
      assert.equal(freeBitsOfBytes(b, size), freeBitsOfBytesOld(b, size))
    }
  }
  assert.equal(freeBitsOfBytes(FIXED_BYTES[0], 16).length, 122)
})

void test("writeUuidRandomBits: byte-identical to string path", async () => {
  const root = path.resolve(import.meta.dirname, "..", "..")
  const algo = (await import(
    pathToFileURL(path.resolve(root, "dist", "algo.js")).href
  )) as {
    uuidToRandomBits: (uuid: string, layout: V8Layout) => string
    DBKEY_LAYOUT: V8Layout
  }
  for (const uuid of FIXED_UUIDS) {
    const expected = algo.uuidToRandomBits(uuid, algo.DBKEY_LAYOUT)
    const w = new BitWriter(expected.length)
    writeUuidRandomBits(uuid, algo.DBKEY_LAYOUT, w)
    const chars: string[] = Array.from({ length: expected.length }, () => "")
    for (let j = 0; j < expected.length; j += 1) {
      chars[j] = andBits(
        shiftRightBits(need(w.buf[Math.floor(j / 8)]), 7 - (j % 8)),
        1
      ).toString()
    }
    assert.equal(chars.join(""), expected)
  }
})
