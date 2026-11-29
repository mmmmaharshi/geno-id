// Worker (Deno Web Worker): dedup a partition of N UUIDs in isolation.

// Driven by `collision-100m.ts`, which fans the work across all cores.

import { type V8Layout } from "../../algo.ts"
import { genUlidV8 } from "../baselines.ts"

const algo = (await import("../../../dist/algo.js")) as {
  genV4Native: () => string

  genV7: () => string

  genGenoID: () => string

  genStructuredGenoID: (l: V8Layout) => string

  DBKEY_LAYOUT: V8Layout
}

const { genV4Native, genV7, genGenoID, genStructuredGenoID, DBKEY_LAYOUT } =
  algo

const MASK64 = (1n << 64n) - 1n

// Parse a UUID string into its 128-bit value as two 64-bit halves.

function uuidToKey(uuid: string): { hi: bigint; lo: bigint } {
  const hex = uuid.length === 36 ? uuid.replace(/-/g, "") : uuid

  const v = BigInt(`0x${hex}`)

  return { hi: (v >> 64n) & MASK64, lo: v & MASK64 }
}

// Compact open-addressing hash set for 128-bit keys (exact dedup).

class Uuid128Set {
  private cap: number

  private mask: number

  private keysHi: BigUint64Array

  private keysLo: BigUint64Array

  private occ: Uint8Array

  constructor(n: number, load = 0.7) {
    let cap = Math.max(16, Math.ceil(n / load))

    cap = 1 << Math.ceil(Math.log2(cap))

    this.cap = cap

    this.mask = cap - 1

    this.keysHi = new BigUint64Array(cap)

    this.keysLo = new BigUint64Array(cap)

    this.occ = new Uint8Array(cap)
  }

  // Returns true if the key was already present (a collision).

  add(hi: bigint, lo: bigint): boolean {
    let idx = Number((hi ^ (lo << 1n)) & BigInt(this.mask))

    while (this.occ[idx] === 1) {
      if (this.keysHi[idx] === hi && this.keysLo[idx] === lo) return true

      idx = (idx + 1) & this.mask
    }

    this.occ[idx] = 1

    this.keysHi[idx] = hi

    this.keysLo[idx] = lo

    return false
  }

  // Insert assuming the key is absent (Bloom prefilter proved it fresh).
  insertFresh(hi: bigint, lo: bigint): void {
    let idx = Number((hi ^ (lo << 1n)) & BigInt(this.mask))

    while (this.occ[idx] === 1) {
      idx = (idx + 1) & this.mask
    }

    this.occ[idx] = 1

    this.keysHi[idx] = hi

    this.keysLo[idx] = lo
  }

  get capacity(): number {
    return this.cap
  }
}

const BLOOM_MIX = 0x9e3779b97f4a7c15n

// Opt-in Bloom prefilter (k=3), mirrored from collision-100m.ts. Exact set
// stays authoritative; default off.
class BloomPrefilter {
  private bits: Uint8Array

  private mask: number

  constructor(n: number, bitsPerKey = 8) {
    let m = Math.max(64, Math.ceil(n * bitsPerKey))

    m = 1 << Math.ceil(Math.log2(m))

    this.bits = new Uint8Array(m >>> 3)

    this.mask = m - 1
  }

  private static rotl64(x: bigint, r: bigint): bigint {
    return ((x << r) | (x >> (64n - r))) & MASK64
  }

  checkOrAdd(hi: bigint, lo: bigint): boolean {
    const h1 = hi ^ lo

    const h2 = (hi * BLOOM_MIX) & MASK64

    const h3 = BloomPrefilter.rotl64(h1, 13n)

    const m = BigInt(this.mask)

    const a = Number(h1 & m)

    const b = Number(h2 & m)

    const c = Number(h3 & m)

    const present =
      (this.bits[a >>> 3] & (1 << (a & 7))) !== 0 &&
      (this.bits[b >>> 3] & (1 << (b & 7))) !== 0 &&
      (this.bits[c >>> 3] & (1 << (c & 7))) !== 0

    this.bits[a >>> 3] |= 1 << (a & 7)

    this.bits[b >>> 3] |= 1 << (b & 7)

    this.bits[c >>> 3] |= 1 << (c & 7)

    return present
  }
}

const MODES: Record<string, () => string> = {
  "v4-native": genV4Native,

  "genoid-v8": genGenoID,

  v7: genV7,

  "genoid-structured": () => genStructuredGenoID(DBKEY_LAYOUT),

  "ulid-v8": genUlidV8,
}

interface WorkerData {
  mode: string

  n: number

  bloom?: boolean
}

// Deno Web Workers receive data via postMessage (no workerData/parentPort).

const ctx = self as unknown as Worker

ctx.addEventListener("message", (e: MessageEvent<WorkerData>) => {
  const { mode, n, bloom: useBloom } = e.data

  if (!Object.prototype.hasOwnProperty.call(MODES, mode)) {
    ctx.postMessage({ error: `Unsupported mode: ${mode}`, n }, [])

    return
  }

  const gen = MODES[mode]

  if (typeof gen !== "function") {
    ctx.postMessage({ error: `Invalid generator for mode: ${mode}`, n }, [])

    return
  }

  const set = new Uuid128Set(n)

  const bloom = useBloom === true ? new BloomPrefilter(n) : null

  let collisions = 0

  for (let i = 0; i < n; i += 1) {
    const { hi, lo } = uuidToKey(gen())

    if (bloom === null) {
      if (set.add(hi, lo)) collisions += 1
    } else if (bloom.checkOrAdd(hi, lo)) {
      if (set.add(hi, lo)) collisions += 1
    } else {
      set.insertFresh(hi, lo)
    }
  }

  const tableMB = (set.capacity * 8 * 2 + set.capacity) / (1024 * 1024)

  ctx.postMessage({ collisions, n, tableMB }, [])
})
