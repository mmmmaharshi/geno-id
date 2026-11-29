import { execFileSync } from "node:child_process"
import { mkdtempSync, writeFileSync } from "node:fs"
import { cpus, tmpdir } from "node:os"
import path from "node:path"

import { andBits, orBits, shiftLeftBits } from "../shared/bitwise.ts"

// P2 — 34B-vs-16B NIST rank-stability scan (draw-size sweep, CPU-pooled).

//

// AGENTS.md notes: "raw-v8 (16B CSPRNG) occasionally shows false-positive NIST

// Failures (1 binary_matrix_rank FAIL at p=0.001). GenoID (34B, with GA) showed

// None. Likely statistical ... 34B draws avoid the low end of the rank

// Distribution." This script quantifies that claim: sweep CSPRNG draw size, and

// For each size run T trials of ONLY the NIST binary_matrix_rank test, counting

// FAILs (p < 0.01).

//

// One pooled CSPRNG fill covers the whole sweep; per-trial bit strings go to

// One newline-delimited file per size (fixed stride, no giant JSON IPC) and

// Python workers pread slices via imap_unordered, each building its own

// Matrix once.

interface RankScanResult {
  size: number

  trials: number

  fails: number

  fail_rate: number
}

const SIZES = [16, 20, 24, 28, 32, 34]

const TRIALS = Number(process.env.RANK_SCAN_TRIALS ?? 60)

// 8k UUIDs => ~1M payload bits each (matrix_rank ~0.78s/call, matches AGENTS.md 1.2M-bit scale)

const N_PER_TRIAL = Number(process.env.RANK_SCAN_N ?? 8000)

const BRIDGE_DIR =
  process.env.RANK_SCAN_BRIDGE ?? path.resolve("src", "scripts")

const POOL_CHUNK = 65_536

// Pool of trial files (one newline-delimited file per size, fixed stride)

// plus a manifest; workers pread slices via imap_unordered and return tiny

// (size, 0/1) ints. Stdout is flushed per size.

const DRIVER = `
import sys, importlib.util, json
from pathlib import Path
from multiprocessing import Pool

spec = importlib.util.spec_from_file_location("nb", Path(sys.argv[1]) / "nist-bridge.py")
nb = importlib.util.module_from_spec(spec); spec.loader.exec_module(nb)
from nist80022.Matrix import Matrix

MX = None

def one(job):
    global MX
    if MX is None:
        MX = Matrix()
    size, fpath, stride, index = job
    with open(fpath, "rb") as fh:
        fh.seek(index * stride)
        bits = fh.read(stride - 1).decode("ascii")
    for _name, _p, ok in MX.binary_matrix_rank_text(bits):
        if not ok:
            return (size, 1)
    return (size, 0)

if __name__ == "__main__":
    workdir = Path(sys.argv[2])
    manifest = json.loads((workdir / "manifest.json").read_text())
    jobs = [
        (m["size"], m["file"], m["stride"], t)
        for m in manifest
        for t in range(m["trials"])
    ]
    fails = {}
    counts = {}
    with Pool() as pool:
        for size, r in pool.imap_unordered(one, jobs, chunksize=1):
            fails[size] = fails.get(size, 0) + r
            counts[size] = counts.get(size, 0) + 1
    out = []
    for m in manifest:
        s = m["size"]
        n = counts.get(s, 0)
        f = fails.get(s, 0)
        out.append({"size": s, "trials": n, "fails": f, "fail_rate": f / n if n else 0})
        print(f"size {s}: {f}/{n} fails", flush=True)
    print(json.dumps(out), flush=True)
`

const stampV8 = (b: Uint8Array): void => {
  b[6] = orBits(andBits(b[6], 0x0f), 0x80)

  b[8] = orBits(andBits(b[8], 0x3f), 0x80)
}

const BYTE_BITS: readonly string[] = Array.from({ length: 256 }, (_, v) =>
  v.toString(2).padStart(8, "0")
)

const SKIPPED_BITS = [48, 49, 50, 51, 64, 65]

// Single continuous bit string: size-byte draw minus version(48..51)+variant(64..65).

export const freeBitsOfBytes = (
  b: Readonly<Uint8Array>,
  size: number
): string => {
  const lim = Math.min(size, b.length)

  const bin: string[] = Array.from({ length: lim }, () => "")

  for (let j = 0; j < lim; j += 1) {
    bin[j] = BYTE_BITS[b[j]]
  }

  const s = bin.join("")

  const total = s.length

  let skip = 0

  for (const idx of SKIPPED_BITS) {
    if (idx < total) {
      skip += 1
    }
  }

  const out: string[] = Array.from({ length: total - skip }, () => "")

  let p = 0

  for (let k = 0; k < total; k += 1) {
    if (k === 48 || k === 49 || k === 50 || k === 51 || k === 64 || k === 65) {
      continue
    }

    out[p] = s[k]

    p += 1
  }

  return out.join("")
}

const main = (): void => {
  const cores = cpus().length

  const tmp = mkdtempSync(path.join(tmpdir(), "rank-scan-"))

  const driverPath = path.join(tmp, "driver.py")

  writeFileSync(driverPath, DRIVER)

  const rows: string[] = ["size,trials,fails,fail_rate"]

  console.log(
    `=== P2: draw-size vs binary_matrix_rank FAIL (${cores} cores) ===`
  )

  console.log("size | trials | fails | fail_rate")

  console.log("-----|--------|-------|----------")

  const totalBytes = SIZES.reduce((a, s) => a + s, 0) * TRIALS * N_PER_TRIAL

  const pool = new Uint8Array(totalBytes)

  for (let off = 0; off < totalBytes; off += POOL_CHUNK) {
    crypto.getRandomValues(
      pool.subarray(off, Math.min(off + POOL_CHUNK, totalBytes))
    )
  }

  let cursor = 0

  const manifest: {
    file: string
    size: number
    stride: number
    trials: number
  }[] = []

  for (const size of SIZES) {
    const lines: string[] = []

    for (let t = 0; t < TRIALS; t += 1) {
      const parts: string[] = Array.from({ length: N_PER_TRIAL }, () => "")

      for (let i = 0; i < N_PER_TRIAL; i += 1) {
        const view = pool.subarray(cursor, cursor + size)

        stampV8(view)

        parts[i] = freeBitsOfBytes(view, size)

        cursor += size
      }

      lines.push(parts.join(""))
    }

    const file = path.join(tmp, `trials-${size}.txt`)

    writeFileSync(file, `${lines.join("\n")}\n`)

    manifest.push({
      file,
      size,
      stride: N_PER_TRIAL * (size * 8 - SKIPPED_BITS.length) + 1,
      trials: TRIALS,
    })
  }

  writeFileSync(path.join(tmp, "manifest.json"), JSON.stringify(manifest))

  const out = execFileSync(
    "python3",

    ["-u", driverPath, BRIDGE_DIR, tmp],

    { encoding: "utf8", maxBuffer: shiftLeftBits(1, 30) }
  )

  const results = JSON.parse(
    out.trim().split("\n").pop() ?? "[]"
  ) as RankScanResult[]

  for (const r of results) {
    rows.push(`${r.size},${r.trials},${r.fails},${r.fail_rate}`)

    console.log(
      `${String(r.size).padStart(4)} | ${String(r.trials).padStart(6)} | ${String(r.fails).padStart(5)} | ${r.fail_rate}`
    )
  }

  writeFileSync("dist/rank-scan.csv", rows.join("\n"))

  console.log(`\nWrote dist/rank-scan.csv`)
}

if (import.meta.main) {
  main()
}
