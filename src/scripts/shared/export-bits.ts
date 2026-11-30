import path from "node:path"
// Shared NIST bit-stream export helpers: hex decoding plus the raw-v8
// Generator (CSPRNG bytes in v8 format, no GA). Previously copied into every
// Src/scripts/export-*.ts and src/scripts/dieharder-common.ts; this module is the
// Single home. Side-effect free apart from reading dist/algo.js like every
// Other export script.
import { pathToFileURL } from "node:url"

import type { V8Layout } from "../../../dist/algo.js"
import {
  andBits,
  orBits,
  shiftLeftBits,
  shiftRightBits,
} from "../../shared/bitwise.ts"
import { need } from "../../shared/need.ts"
import { mulberry32 } from "./seeded.ts"

const root = path.resolve(import.meta.dirname, "..", "..", "..")

const algo = (await import(
  pathToFileURL(path.join(root, "dist", "algo.js")).href
)) as {
  composeStructured: (
    layout: V8Layout,
    parentA: Uint8Array,
    parentB: Uint8Array,
    fieldSelect: number
  ) => Uint8Array

  repairConstraints: (
    layout: V8Layout,
    bytes: Uint8Array,
    nextInt?: (bound: number) => number
  ) => number

  toUuidString: (b: Uint8Array) => string
}

const { composeStructured, repairConstraints, toUuidString } = algo

export const hexVal = (c: number): number => {
  if (c >= 48 && c <= 57) {
    return c - 48
  }

  if (c >= 97 && c <= 102) {
    return c - 87
  }

  return 0
}

export const genRawV8 = (): string => {
  const bytes = new Uint8Array(16)

  crypto.getRandomValues(bytes)

  bytes[6] = orBits(andBits(bytes[6], 0x0f), 0x80)

  bytes[8] = orBits(andBits(bytes[8], 0x3f), 0x80)

  return toUuidString(bytes)
}

export const seededBoundedInt = (
  rand: () => number
): ((bound: number) => number) => {
  const nextUint32 = (): number => Math.floor(rand() * 4294967296)

  return (bound: number): number => {
    if (!Number.isInteger(bound) || bound < 1) {
      throw new RangeError("seededBoundedInt bad bound")
    }

    if (bound === 1) {
      return 0
    }

    const limit = Math.floor(4294967296 / bound) * bound

    for (;;) {
      const v = nextUint32()

      if (v < limit) {
        return v % bound
      }
    }
  }
}

export const genSeededStructured = (
  layout: V8Layout,
  seed: number
): (() => string) => {
  const rand = mulberry32(seed)

  const nextByte = (): number => Math.floor(rand() * 256)

  const nextInt = seededBoundedInt(rand)

  return () => {
    const parentA = new Uint8Array(16)

    const parentB = new Uint8Array(16)

    for (let i = 0; i < 16; i += 1) {
      parentA[i] = nextByte()

      parentB[i] = nextByte()
    }

    const fieldSelect = Math.floor(rand() * 4_294_967_296)

    const child = composeStructured(layout, parentA, parentB, fieldSelect)

    repairConstraints(layout, child, nextInt)

    return toUuidString(child)
  }
}

export const resolveStructuredGen = (
  unseeded: () => string,
  layout: V8Layout,
  seed: number | undefined,
  unseededLabel: string
): { gen: () => string; label: string } => {
  if (seed === undefined || Number.isNaN(seed)) {
    return { gen: unseeded, label: "arm=" + unseededLabel }
  }

  const seeded = genSeededStructured(layout, seed)

  return { gen: (): string => seeded(), label: "seeded seed=" + String(seed) }
}

export const HEX_STARTS = [
  0, 2, 4, 6, 9, 11, 14, 16, 19, 21, 24, 26, 28, 30, 32, 34,
]

export const STANDARD_FREE_MASK = [
  0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x0f, 0xff, 0x3f, 0xff, 0xff, 0xff,

  0xff, 0xff, 0xff, 0xff,
]

export const uuidToFreeBits = (uuid: string): string => {
  const out: string[] = Array.from({ length: 122 }, () => "")

  let p = 0

  for (let i = 0; i < 16; i += 1) {
    const idx = HEX_STARTS[i]

    const hi = hexVal(need(uuid.codePointAt(idx)))

    const lo = hexVal(need(uuid.codePointAt(idx + 1)))

    const v = orBits(shiftLeftBits(hi, 4), lo)

    const free = andBits(v, STANDARD_FREE_MASK[i])

    for (let b = 0; b < 8; b += 1) {
      if (andBits(STANDARD_FREE_MASK[i], shiftLeftBits(1, b))) {
        out[p] = andBits(shiftRightBits(free, b), 1) ? "1" : "0"

        p += 1
      }
    }
  }

  return out.join("")
}
