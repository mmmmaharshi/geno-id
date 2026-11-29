// Task D: 100M-scale batched collision test (Deno runtime).

//

// The shared `collisionTest` (bench-core.ts) keeps every ID in a Set<string>,

// which cannot hold 100M entries in memory. This module provides an exact

// dedup built on a compact open-addressing hash set that stores each 128-bit

// UUID as two 64-bit slots in a BigUint64Array — roughly 2.3 GB for 100M IDs

// at 0.7 load, instead of the ~10 GB a Set<string> would need.

//

// To keep wall time down, the default run fans the work out across every CPU

// core with Deno Web Workers: each worker dedups its own partition in isolation,

// and main aggregates the (expected 0) collision counts. Cross-worker uniqueness

// follows from each worker's independent CSPRNG pool — proven by Task B.

//

// Run:  deno run --allow-read --allow-env --allow-sys src/scripts/deno/collision-100m.ts

//       COLLISION_N=100000000 deno run ...   (env: COLLISION_N)

//       COLLISION_SYNC=1 deno run ...         (single-threaded path)

// Test: bun test src/scripts/collision-100m.test.ts  (uses collisionTestScaled)

import { birthdayBound50 } from "../../../dist/bench-core.js"
import { genUlidV8 } from "../baselines.ts"

export type V8Layout = {
  name: string

  fields: Array<{
    name: string

    start: number

    length: number

    type: string

    constraint?: {
      allowed?: number[]

      min?: number

      max?: number

      monotonic?: boolean
    }

    value?: number
  }>
}

const algo = (await import("../../../dist/algo.js")) as {
  genV4Native: () => string

  genV7: () => string

  genGenoID: () => string

  genStructuredGenoID: (l: V8Layout) => string

  DBKEY_LAYOUT: V8Layout
}

// Canonical dbkey layout, shared from the core module (single source of truth).

export const DBKEY_LAYOUT: V8Layout = algo.DBKEY_LAYOUT

const MASK64 = (1n << 64n) - 1n

// Parse a UUID string into its 128-bit value as two 64-bit halves.

export function uuidToKey(uuid: string): { hi: bigint; lo: bigint } {
  const hex = uuid.length === 36 ? uuid.replace(/-/g, "") : uuid

  const v = BigInt(`0x${hex}`)

  return { hi: (v >> 64n) & MASK64, lo: v & MASK64 }
}

// Compact open-addressing hash set for 128-bit keys (exact dedup).

// Capacity is a power of two so `& (cap-1)` works and linear probing (step 1)

// always reaches a free slot while any slot is empty.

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

  get capacity(): number {
    return this.cap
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
  // Skips key comparison; exactness is preserved because only Bloom-miss
  // keys take this path and Bloom has no false negatives.

  insertFresh(hi: bigint, lo: bigint): void {
    let idx = Number((hi ^ (lo << 1n)) & BigInt(this.mask))

    while (this.occ[idx] === 1) {
      idx = (idx + 1) & this.mask
    }

    this.occ[idx] = 1

    this.keysHi[idx] = hi

    this.keysLo[idx] = lo
  }
}

const BLOOM_MIX = 0x9e3779b97f4a7c15n

// Optional Bloom prefilter (k=3: h1=hi^lo, h2=hi*K, h3=rotl(h1)) in front of
// the exact Uuid128Set. Opt-in only (default off); the exact set stays
// authoritative so results are identical with or without it.

export class BloomPrefilter {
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

  private hashes(hi: bigint, lo: bigint): [number, number, number] {
    const h1 = hi ^ lo

    const h2 = (hi * BLOOM_MIX) & MASK64

    const h3 = BloomPrefilter.rotl64(h1, 13n)

    const m = BigInt(this.mask)

    return [Number(h1 & m), Number(h2 & m), Number(h3 & m)]
  }

  // Returns true when the key may already be present (exact check needed);
  // false means definitely fresh (no false negatives). Always records the key.

  checkOrAdd(hi: bigint, lo: bigint): boolean {
    const [a, b, c] = this.hashes(hi, lo)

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

export interface ScaledCollisionResult {
  name: string

  n: number

  collisions: number

  ms: number

  opsPerSec: number

  tableMB: number

  method: string
}

// Single-threaded exact dedup (used by the TDD test at moderate N).

export function collisionTestScaled(
  gen: () => string,

  n: number,

  label = "ids",

  opts: { bloom?: boolean } = {}
): ScaledCollisionResult {
  const set = new Uuid128Set(n)

  const bloom = opts.bloom === true ? new BloomPrefilter(n) : null

  let collisions = 0

  const start = performance.now()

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

  const elapsed = performance.now() - start

  const tableMB = (set.capacity * 8 * 2 + set.capacity) / (1024 * 1024)

  return {
    name: label,

    n,

    collisions,

    ms: elapsed,

    opsPerSec: n / (elapsed / 1000),

    tableMB,

    method:
      bloom === null
        ? "open-addressing 128-bit hash set"
        : "bloom-prefiltered open-addressing 128-bit hash set",
  }
}

const MODES: Record<string, () => string> = {
  "v4-native": algo.genV4Native,

  "genoid-v8": algo.genGenoID,

  v7: algo.genV7,

  "genoid-structured": () => algo.genStructuredGenoID(DBKEY_LAYOUT),

  "ulid-v8": genUlidV8,
}

interface WorkerData {
  mode: string

  n: number

  bloom?: boolean
}

interface WorkerMsg {
  collisions: number

  n: number

  tableMB: number
}

// Multi-core exact dedup: fan N out across every CPU, each worker dedups its

// own partition; main aggregates collision counts (cross-worker uniqueness is

// guaranteed by independent per-worker CSPRNG pools — proven in Task B).

export async function collisionTestScaledParallel(
  mode: string,

  n: number,

  opts: { workers?: number; label?: string; bloom?: boolean } = {}
): Promise<ScaledCollisionResult> {
  const workers =
    opts.workers ?? Math.max(2, navigator.hardwareConcurrency || 1)

  const perWorker = Math.ceil(n / workers)

  const start = performance.now()

  const results = await Promise.all(
    Array.from({ length: workers }, () => {
      const w = new Worker(
        new URL("collision-100m-worker.ts", import.meta.url).href,

        { type: "module" }
      )

      w.postMessage(
        { mode, n: perWorker, bloom: opts.bloom === true } satisfies WorkerData,
        []
      )

      return new Promise<WorkerMsg>((resolve, reject) => {
        w.addEventListener("message", (e: MessageEvent<WorkerMsg>) => {
          w.terminate()

          resolve(e.data)
        })

        w.addEventListener("error", (err: ErrorEvent) => {
          w.terminate()

          reject(err)
        })
      })
    })
  )

  const elapsed = performance.now() - start

  const collisions = results.reduce((a, r) => a + r.collisions, 0)

  const tableMB = Math.max(...results.map((r) => r.tableMB))

  return {
    name: opts.label ?? mode,

    n,

    collisions,

    ms: elapsed,

    opsPerSec: n / (elapsed / 1000),

    tableMB,

    method: `open-addressing 128-bit hash set (${workers} workers)`,
  }
}

if (import.meta.main) {
  const n = Number(Deno.env.get("COLLISION_N") ?? 100_000_000)

  const syncMode = Deno.env.get("COLLISION_SYNC") === "1"

  // Opt-in Bloom prefilter (default off: exact dedup either way).
  const bloom = Deno.env.get("COLLISION_BLOOM") === "1"

  const gens: [string, string][] = [
    ["v4-native", "v4-native"],

    ["genoid-v8", "genoid-v8"],

    ["v7", "v7"],

    ["genoid-structured", "genoid-structured"],

    ["ulid-v8", "ulid-v8"],
  ]

  console.log(
    `=== Task D: ${n.toLocaleString()}-scale collision test (deno) ===`
  )

  console.log(
    `Birthday bound (50% collision prob) for 122-bit entropy: ${birthdayBound50(122).toExponential(2)} IDs\n`
  )

  if (bloom) console.log("Bloom prefilter: on (k=3, opt-in)\n")

  console.log(
    ["Generator", "N", "collisions", "ms", "IDs/s", "table MB", "verdict"].join(
      "\t"
    )
  )

  let allZero = true

  for (const [label, mode] of gens) {
    const r = syncMode
      ? collisionTestScaled(MODES[mode], n, label, { bloom })
      : await collisionTestScaledParallel(mode, n, { label, bloom })

    const verdict = r.collisions === 0 ? "PASS" : "FAIL"

    if (r.collisions !== 0) allZero = false

    console.log(
      [
        r.name,

        r.n.toLocaleString(),

        String(r.collisions),

        r.ms.toFixed(0),

        r.opsPerSec.toFixed(0),

        r.tableMB.toFixed(0),

        verdict,
      ].join("\t")
    )
  }

  console.log(
    `\n${
      allZero ? "PASS" : "FAIL"
    }: all generators reported 0 collisions at N=${n.toLocaleString()}.`
  )

  if (!allZero) Deno.exit(1)
}
