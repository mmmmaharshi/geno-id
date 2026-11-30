import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import path from "node:path"
import { test } from "node:test"

const root = path.resolve(import.meta.dirname, "..", "..")

const bridge = path.join(root, "src", "scripts", "nist-bridge.py")

const loadBridge = (snippet: string): string =>
  execFileSync(
    "python",
    [
      "-c",
      `import importlib.util; spec = importlib.util.spec_from_file_location("nb", ${JSON.stringify(bridge)}); nb = importlib.util.module_from_spec(spec); spec.loader.exec_module(nb); ${snippet}`,
    ],
    { encoding: "utf8", timeout: 120_000 }
  )

void test("nist-bridge run_config states streams, bits per stream, blocks, and library", () => {
  const out = loadBridge(
    "import json; print(json.dumps(nb.run_config('demo', 1_220_000)))"
  )
  const config = JSON.parse(out) as {
    streams: number
    bits_per_stream: number
    block_sizes: { block_frequency: number }
    library: { name: string; version: string }
  }
  assert.equal(config.streams, 1)
  assert.equal(config.bits_per_stream, 1_220_000)
  assert.deepEqual(config.block_sizes.block_frequency, 128)
  assert.equal(config.library.name, "nist80022")
  assert.match(config.library.version, /^\d+\.\d+/u)
})

void test("nist-bridge run_config compares the stream count against the 100-stream bar", () => {
  const out = loadBridge(
    "import json; print(json.dumps(nb.run_config('demo', 1_220_000)))"
  )
  const config = JSON.parse(out) as {
    stream_bar: number
    meets_stream_bar: boolean
  }
  assert.equal(config.stream_bar, 100)
  assert.equal(config.meets_stream_bar, false)
})

void test("nist-bridge run header words withdrawn status as legacy sanity check", () => {
  const out = loadBridge(
    String.raw`print('\n'.join(nb.format_run_header([nb.run_config('demo', 1_220_000)])))`
  )
  assert.match(out, /legacy sanity check/iu)
  assert.match(out, /withdrawn/iu)
  assert.match(out, /not certification/iu)
  assert.match(out, /nist80022/iu)
  assert.match(out, /streams: 1/iu)
})

void test("nist-bridge weekly serial marker keeps its (test, p, passed) shape", () => {
  const out = loadBridge(
    "import json; print(json.dumps(nb.serial_skipped_marker()))"
  )
  const marker = JSON.parse(out) as [string, string, boolean]
  assert.equal(marker[0], "serial(m=8)")
  assert.match(marker[1], /weekly-only/u)
  assert.equal(marker[2], true)
})

void test("nist-bridge --json envelope keeps results as a top-level array", () => {
  const out = loadBridge(
    `import json; print(json.dumps(nb.json_payload(nb.run_config(${String.fromCodePoint(34)}demo${String.fromCodePoint(34)}, 1000), [{${String.fromCodePoint(34)}test${String.fromCodePoint(34)}: ${String.fromCodePoint(34)}monobit${String.fromCodePoint(34)}, ${String.fromCodePoint(34)}p${String.fromCodePoint(34)}: ${String.fromCodePoint(34)}0.5${String.fromCodePoint(34)}, ${String.fromCodePoint(34)}passed${String.fromCodePoint(34)}: True}])))`
  )
  const payload = JSON.parse(out) as {
    results: unknown[]
    run_config: { label: string }
    version: number
  }
  assert.equal(payload.version, 1)
  assert.equal(payload.run_config.label, "demo")
  assert.ok(Array.isArray(payload.results))
  assert.equal(payload.results.length, 1)
})

void test("nist-bridge gate runs the heavy battery only on screen failure or weekly demand", () => {
  const out = loadBridge(
    "print(nb.gate_decision(True, False), nb.gate_decision(False, False), nb.gate_decision(True, True))"
  )
  assert.equal(out.trim(), "False True True")
})
