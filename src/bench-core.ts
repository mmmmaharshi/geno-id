export interface BenchResult {
  n: number
  elapsed: number
  opsPerSec: number
}

export const benchSync = (fn: () => string, n: number): BenchResult => {
  if (n <= 0) {
    return { elapsed: 0, n, opsPerSec: 0 }
  }
  let sink = 0
  const start = performance.now()
  for (let i = 0; i < n; i += 1) {
    sink += fn().codePointAt(0) ?? 0
  }
  const elapsed = performance.now() - start
  if (sink === -1) {
    throw new Error("unreachable")
  }
  return { elapsed, n, opsPerSec: n / (elapsed / 1000) }
}

export const benchAsyncBatched = async (
  fn: () => Promise<string>,
  n: number,
  batchSize = 1000
): Promise<BenchResult> => {
  const start = performance.now()
  const runBatch = async (done: number): Promise<void> => {
    if (done >= n) {
      return
    }
    const b = Math.min(batchSize, n - done)
    const pending: Promise<string>[] = []
    Array.from({ length: b }, () => pending.push(fn()))
    await Promise.all(pending)
    return runBatch(done + b)
  }
  await runBatch(0)
  const elapsed = performance.now() - start
  return { elapsed, n, opsPerSec: n / (elapsed / 1000) }
}

export const birthdayBound50 = (entropyBits: number): number => {
  if (entropyBits <= 0) {
    return 0
  }
  const spaceSize = 2 ** entropyBits
  return 1.1774 * Math.sqrt(spaceSize)
}

export const collisionTest = (fn: () => string, n: number): number => {
  const set = new Set<string>()
  let collisions = 0
  for (let i = 0; i < n; i += 1) {
    const v = fn()
    if (set.has(v)) {
      collisions += 1
    } else {
      set.add(v)
    }
  }
  return collisions
}

export const collisionTestAsync = async (
  fn: () => Promise<string>,
  n: number,
  batchSize = 1000
): Promise<number> => {
  // WebCrypto is awaited one call at a time in the sequential form, and
  // Playwright's WebKit build resolves each SubtleCrypto call in ~15 ms.
  // 20,000 sequential calls therefore take ~304 s and blow the 300 s run
  // Timeout, so the batch is issued concurrently and the duplicate count is
  // Taken over the completed set. The count is order-independent, so the
  // Result is unchanged.
  const set = new Set<string>()
  let collisions = 0
  const runBatch = async (done: number): Promise<number> => {
    if (done >= n) {
      return collisions
    }
    const b = Math.min(batchSize, n - done)
    const pending: Promise<string>[] = []
    Array.from({ length: b }, () => pending.push(fn()))
    const batch = await Promise.all(pending)
    for (const v of batch) {
      if (set.has(v)) {
        collisions += 1
      } else {
        set.add(v)
      }
    }
    return runBatch(done + b)
  }
  const count = await runBatch(0)
  return count
}

const hexValFast = (c: number): number => {
  if (c >= 48 && c <= 57) {
    return c - 48
  }
  if (c >= 97 && c <= 102) {
    return c - 87
  }
  if (c >= 65 && c <= 70) {
    return c - 55
  }
  return 0
}

export const uuidToKeyFast = (uuid: string): bigint => {
  let key = 0n
  for (let i = 0; i < uuid.length; i += 1) {
    const c = uuid.codePointAt(i) ?? 0
    if (c === 45) {
      continue
    }
    key = key * 16n + BigInt(hexValFast(c))
  }
  return key
}

export const collisionTestBigInt = (fn: () => string, n: number): number => {
  const set = new Set<bigint>()
  let collisions = 0
  for (let i = 0; i < n; i += 1) {
    const v = uuidToKeyFast(fn())
    if (set.has(v)) {
      collisions += 1
    } else {
      set.add(v)
    }
  }
  return collisions
}

export interface CollisionSortOptions {
  readonly prefilter?: boolean | number
}

// Partitioned-hash with disk-spilled runs would bound RAM past ~10M rows; skipped, external sort needs async spill.

const parseSegment = (uuid: string, start: number, end: number): number => {
  let w = 0
  for (let j = start; j < end; j += 1) {
    w = w * 16 + hexValFast(uuid.codePointAt(j) ?? 0)
  }
  return w
}

const parseUuidRow = (uuid: string, words: Uint32Array, off: number): void => {
  if (uuid.length === 36) {
    words[off] = parseSegment(uuid, 28, 36)
    words[off + 1] =
      parseSegment(uuid, 19, 23) * 65_536 + parseSegment(uuid, 24, 28)
    words[off + 2] =
      parseSegment(uuid, 9, 13) * 65_536 + parseSegment(uuid, 14, 18)
    words[off + 3] = parseSegment(uuid, 0, 8)
    return
  }
  let m0 = 0
  let m1 = 0
  let m2 = 0
  let m3 = 0
  let nibbles = 0
  for (let j = 0; j < uuid.length; j += 1) {
    const c = uuid.codePointAt(j) ?? 0
    if (c === 45) {
      continue
    }
    const v = hexValFast(c)
    const slot = Math.floor(nibbles / 8)
    if (slot === 0) {
      m0 = m0 * 16 + v
    } else if (slot === 1) {
      m1 = m1 * 16 + v
    } else if (slot === 2) {
      m2 = m2 * 16 + v
    } else {
      m3 = m3 * 16 + v
    }
    nibbles += 1
  }
  words[off] = m3
  words[off + 1] = m2
  words[off + 2] = m1
  words[off + 3] = m0
}

const radixPass = (
  src: Uint32Array,
  dst: Uint32Array,
  n: number,
  word: number,
  div: number,
  counts: Uint32Array
): void => {
  counts.fill(0)
  for (let i = 0, o = 0; i < n; i += 1, o += 4) {
    counts[Math.trunc(src[o + word] / div) % 65_536] += 1
  }
  let sum = 0
  for (let b = 0; b < 65_536; b += 1) {
    const c = counts[b]
    counts[b] = sum
    sum += c
  }
  for (let i = 0, o = 0; i < n; i += 1, o += 4) {
    const key = Math.trunc(src[o + word] / div) % 65_536
    const p = counts[key] * 4
    counts[key] += 1
    dst[p] = src[o]
    dst[p + 1] = src[o + 1]
    dst[p + 2] = src[o + 2]
    dst[p + 3] = src[o + 3]
  }
}

const radixSortRows = (
  cur: Uint32Array,
  aux: Uint32Array,
  n: number
): Uint32Array => {
  const counts = new Uint32Array(65_536)
  let src = cur
  let dst = aux
  for (let word = 0; word < 4; word += 1) {
    radixPass(src, dst, n, word, 1, counts)
    const t0 = src
    src = dst
    dst = t0
    radixPass(src, dst, n, word, 65_536, counts)
    const t1 = src
    src = dst
    dst = t1
  }
  return src
}

const countAdjacentDupes = (sorted: Uint32Array, n: number): number => {
  let collisions = 0
  for (let k = 1, p = 0; k < n; k += 1, p += 4) {
    const o = p + 4
    if (
      sorted[p] === sorted[o] &&
      sorted[p + 1] === sorted[o + 1] &&
      sorted[p + 2] === sorted[o + 2] &&
      sorted[p + 3] === sorted[o + 3]
    ) {
      collisions += 1
    }
  }
  return collisions
}

const M32 = 4_294_967_296

const mulU32 = (a: number, b: number): number => {
  const p = Math.imul(a, b)
  if (p < 0) {
    return p + M32
  }
  return p
}

const hashWords = (
  w0: number,
  w1: number,
  w2: number,
  w3: number,
  seed: number,
  prime: number
): number => {
  let h = seed
  h = (mulU32(h, prime) + w0) % M32
  h = (mulU32(h, prime) + w1) % M32
  h = (mulU32(h, prime) + w2) % M32
  h = (mulU32(h, prime) + w3) % M32
  return h
}

export const collisionTestSorted = (
  fn: () => string,
  n: number,
  opts?: CollisionSortOptions
): number => {
  if (n <= 0) {
    return 0
  }
  const words = new Uint32Array(n * 4)
  const pre = opts?.prefilter ?? false
  if (pre === false) {
    for (let i = 0; i < n; i += 1) {
      parseUuidRow(fn(), words, i * 4)
    }
    const aux = new Uint32Array(n * 4)
    return countAdjacentDupes(radixSortRows(words, aux, n), n)
  }
  const bitsPerKey = typeof pre === "number" ? pre : 12
  const m = Math.max(64, Math.ceil((n * bitsPerKey) / 8) * 8)
  const k = Math.min(30, Math.max(1, Math.round(bitsPerKey * Math.LN2)))
  const bits = new Uint8Array(m / 8)
  let positive = false
  for (let i = 0, o = 0; i < n; i += 1, o += 4) {
    parseUuidRow(fn(), words, o)
    const h1 = hashWords(
      words[o],
      words[o + 1],
      words[o + 2],
      words[o + 3],
      0x9e_37_79_b1,
      0x01_00_01_93
    )
    let h2 = hashWords(
      words[o + 3],
      words[o + 2],
      words[o + 1],
      words[o],
      0x85_eb_ca_6b,
      0x01_00_01_b3
    )
    if (h2 === 0) {
      h2 = 1
    }
    let seen = true
    for (let j = 0; j < k; j += 1) {
      const pos = (h1 + j * h2) % m
      const bit = 2 ** (pos % 8)
      if (Math.trunc(bits[Math.trunc(pos / 8)] / bit) % 2 === 0) {
        seen = false
        break
      }
    }
    if (seen) {
      positive = true
    } else {
      for (let j = 0; j < k; j += 1) {
        const pos = (h1 + j * h2) % m
        const at = Math.trunc(pos / 8)
        const bit = 2 ** (pos % 8)
        if (Math.trunc(bits[at] / bit) % 2 === 0) {
          bits[at] += bit
        }
      }
    }
  }
  if (!positive) {
    return 0
  }
  const aux = new Uint32Array(n * 4)
  return countAdjacentDupes(radixSortRows(words, aux, n), n)
}

// ---------------------------------------------------------------------------
// Repeated-trial statistics + significance testing.
//
// Every throughput benchmark runs a single trial in the old code, so the
// Printed ops/sec is a point estimate with no error bounds. The functions
// Below turn a benchmark into N repeated trials and expose the summary
// Statistics (mean / std / CV / 95% CI) plus a Welch t-test so we can say
// Whether two generators are statistically distinguishable.
// ---------------------------------------------------------------------------

export interface BenchStats {
  /** Inner sample size per trial (e.g. 500_000 IDs generated). */
  n: number
  /** Number of repeated trials. */
  trials: number
  mean: number
  /** Sample standard deviation (n − 1). */
  std: number
  /** Coefficient of variation (std / mean). */
  cv: number
  min: number
  max: number
  /** 95% confidence interval of the mean, [lower, upper]. */
  ci95: [number, number]
  /** Raw per-trial ops/sec values. */
  samples: number[]
}

// Upper 0.025 quantile (two-tailed 95% CI critical value) for Student's t.
// Exact for small integer degrees of freedom; normal approximation (1.96) beyond.
const T_CRIT_95: Record<number, number> = {
  1: 12.706,
  10: 2.228,
  11: 2.201,
  12: 2.179,
  13: 2.16,
  14: 2.145,
  15: 2.131,
  16: 2.12,
  17: 2.11,
  18: 2.101,
  19: 2.093,
  2: 4.303,
  20: 2.086,
  21: 2.08,
  22: 2.074,
  23: 2.069,
  24: 2.064,
  25: 2.06,
  26: 2.056,
  27: 2.052,
  28: 2.048,
  29: 2.045,
  3: 3.182,
  4: 2.776,
  5: 2.571,
  6: 2.447,
  7: 2.365,
  8: 2.306,
  9: 2.262,
}

const studentTCritical95 = (df: number): number => {
  if (df <= 0) {
    return 0
  }
  if (df >= 30) {
    return 1.96
  }
  return T_CRIT_95[df] ?? 1.96
}

const summarize = (
  samples: number[],
  n: number,
  trials: number
): BenchStats => {
  const mean = samples.reduce((a, b) => a + b, 0) / trials
  let variance = 0
  if (trials > 1) {
    variance =
      samples.reduce((total, sample) => total + (sample - mean) ** 2, 0) /
      (trials - 1)
  }
  const std = Math.sqrt(variance)
  let cv = 0
  if (mean > 0) {
    cv = std / mean
  }
  const min = Math.min(...samples)
  const max = Math.max(...samples)
  let standardError = 0
  if (trials > 1) {
    standardError = std / Math.sqrt(trials)
  }
  const margin = studentTCritical95(trials - 1) * standardError
  return {
    ci95: [mean - margin, mean + margin],
    cv,
    max,
    mean,
    min,
    n,
    samples,
    std,
    trials,
  }
}

export const benchRepeated = (
  fn: () => string,
  n: number,
  trials = 10,
  warmupTrials = 3
): BenchStats => {
  // Discard warmup pass(es): the first run pays JIT compilation (and any
  // Lazy one-time allocation) which would inflate variance and bias the mean
  // Low. Only the steady-state trials are summarized.
  for (let i = 0; i < warmupTrials; i += 1) {
    benchSync(fn, n)
  }
  const samples = Array.from(
    { length: trials },
    () => benchSync(fn, n).opsPerSec
  )
  return summarize(samples, n, trials)
}

export const benchRepeatedAsync = async (
  fn: () => Promise<string>,
  n: number,
  trials = 10,
  batchSize = 1000
): Promise<BenchStats> => {
  const samples: number[] = []
  const runTrial = async (trial: number): Promise<void> => {
    if (trial >= trials) {
      return
    }
    const result = await benchAsyncBatched(fn, n, batchSize)
    samples.push(result.opsPerSec)
    return runTrial(trial + 1)
  }
  await runTrial(0)
  return summarize(samples, n, trials)
}
