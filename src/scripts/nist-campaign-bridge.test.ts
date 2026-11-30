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

void test("bridge pins the 30-stream fast campaign bar", () => {
  const out = loadBridge(
    'import json; print(json.dumps({"streams": nb.NIST_CAMPAIGN_STREAMS, "bits": nb.NIST_CAMPAIGN_BITS_PER_STREAM, "alpha": nb.NIST_CAMPAIGN_ALPHA}))'
  )
  assert.deepEqual(JSON.parse(out), {
    streams: 30,
    bits: 1_000_000,
    alpha: 0.01,
  })
})

void test("bridge proportion verdict follows the SP 800-22 interval", () => {
  const out = loadBridge(
    "import json; print(json.dumps([nb.proportion_verdict(99, 100), nb.proportion_verdict(90, 100)]))"
  )
  const [pass, fail] = JSON.parse(out) as { passed: boolean }[]
  assert.equal(pass.passed, true)
  assert.equal(fail.passed, false)
})

void test("bridge uniformity verdict is chi-square over ten bins at alpha 0.01", () => {
  const out = loadBridge(
    "import json; even=[i/100 for i in range(100)]; print(json.dumps(nb.uniformity_verdict(even)))"
  )
  const verdict = JSON.parse(out) as { passed: boolean; p: number }
  assert.ok(verdict.p > 0.01)
  assert.equal(verdict.passed, true)
})

void test("bridge campaign summary records proportion plus uniformity per test", () => {
  const out = loadBridge(
    "import json; p={'monobit': [(i + 0.5) / 100 for i in range(100)]}; print(json.dumps(nb.summarize_campaign(p)))"
  )
  const rows = JSON.parse(out) as {
    test: string
    passes: number
    proportion: number
    uniformity_p: number
    passed: boolean
  }[]
  assert.equal(rows.length, 1)
  assert.equal(rows[0].test, "monobit")
  assert.equal(rows[0].passes, 99)
  assert.equal(rows[0].proportion, 0.99)
  assert.equal(rows[0].passed, true)
})

void test("bridge numeric_pvals splits excursion states and drops errors", () => {
  const out = loadBridge(
    `import json; print(json.dumps([nb.numeric_pvals(0.5), nb.numeric_pvals("0.1, 0.2"), nb.numeric_pvals("insufficient cycles")]))`
  )
  assert.deepEqual(JSON.parse(out), [[0.5], [0.1, 0.2], []])
})

void test("bridge campaign summary skips tests with no numeric p-values", () => {
  const out = loadBridge(
    `import json; print(json.dumps(nb.summarize_campaign({})))`
  )
  assert.deepEqual(JSON.parse(out), [])
})
