/// <reference types="node" />

import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import path from "node:path"
import { test } from "node:test"

import {
  NIST_CAMPAIGN_ALPHA,
  NIST_CAMPAIGN_BITS_PER_STREAM,
  NIST_CAMPAIGN_STREAMS,
  NIST_DROPPED_TESTS,
  NIST_KEPT_TESTS,
  attachNistCampaignResults,
  buildNistCampaignRecord,
  parseNistCampaignRows,
} from "./stats-evidence-core.ts"

const root = path.resolve(import.meta.dirname, "..", "..")

const bridge = path.join(root, "src", "scripts", "nist-bridge.py")

const loadBridge = (snippet: string): string =>
  execFileSync(
    "python",
    [
      "-c",
      `import importlib.util; spec = importlib.util.spec_from_file_location("nb", ${JSON.stringify(bridge)}); nb = importlib.util.module_from_spec(spec); spec.loader.exec_module(nb); ${snippet}`,
    ],
    { encoding: "utf8", timeout: 300_000 }
  )

const bridgeJson = (expression: string): unknown =>
  JSON.parse(loadBridge(`import json; print(json.dumps(${expression}))`))

void test("fast campaign pins 30 streams of 1M bits at alpha 0.01", () => {
  assert.equal(NIST_CAMPAIGN_STREAMS, 30)
  assert.equal(NIST_CAMPAIGN_BITS_PER_STREAM, 1_000_000)
  assert.equal(NIST_CAMPAIGN_ALPHA, 0.01)
})

void test("fast campaign record pins one layout to 30 streams of 1M bits", () => {
  const record = buildNistCampaignRecord("dbkey")
  assert.equal(record.layout, "dbkey")
  assert.equal(record.streams, 30)
  assert.equal(record.bitsPerStream, 1_000_000)
  assert.equal(record.totalBits, 30_000_000)
  assert.equal(record.alpha, 0.01)
  assert.equal(record.seeds.length, 30)
})

void test("bridge clopper-pearson vectors lock the 30/30 and 29/30 intervals", () => {
  const perfect = bridgeJson("nb.clopper_pearson(30, 30)") as [number, number]
  assert.ok(Math.abs(perfect[0] - 0.8381060971932603) < 1e-12)
  assert.equal(perfect[1], 1)
  const oneMiss = bridgeJson("nb.clopper_pearson(29, 30)") as [number, number]
  assert.ok(oneMiss[0] > 0.7 && oneMiss[0] < 29 / 30)
  assert.ok(oneMiss[1] > 29 / 30 && oneMiss[1] <= 1)
})

void test("triage is single-sourced: TS pins match the bridge exactly", () => {
  const triage = bridgeJson(
    "[list(nb.FAST_KEPT_TESTS), list(nb.FAST_DROPPED_TESTS)]"
  ) as [string[], string[]]
  assert.deepEqual([...NIST_KEPT_TESTS].toSorted(), [...triage[0]].toSorted())
  assert.deepEqual(
    [...NIST_DROPPED_TESTS].toSorted(),
    [...triage[1]].toSorted()
  )
  assert.equal(NIST_KEPT_TESTS.length, 9)
  assert.equal(NIST_DROPPED_TESTS.length, 6)
  const coverage = bridgeJson(
    "{t: [s for s in nb.FAST_DROPPED_SECTIONS if s in t] for t in list(nb.FAST_KEPT_TESTS) + list(nb.FAST_DROPPED_TESTS)}"
  ) as Record<string, string[]>
  for (const name of NIST_KEPT_TESTS) {
    assert.deepEqual(coverage[name], [], `${name} runs in fast mode`)
  }
  for (const name of NIST_DROPPED_TESTS) {
    assert.ok(coverage[name].length > 0, `${name} is skipped in fast mode`)
  }
  for (const name of [...NIST_KEPT_TESTS, ...NIST_DROPPED_TESTS]) {
    assert.ok(!name.includes("serial"), `${name} is not triaged`)
  }
  assert.equal(
    new Set([...NIST_KEPT_TESTS, ...NIST_DROPPED_TESTS]).size,
    NIST_KEPT_TESTS.length + NIST_DROPPED_TESTS.length
  )
})

void test("bridge dropped() guard gates sections in fast mode only", () => {
  assert.equal(bridgeJson("nb.dropped('matrix_rank', True)"), true)
  assert.equal(bridgeJson("nb.dropped('spectral', True)"), true)
  assert.equal(bridgeJson("nb.dropped('monobit', True)"), false)
  assert.equal(bridgeJson("nb.dropped('matrix_rank', False)"), false)
})

void test("campaign rows carry exact clopper-pearson bounds plus uniformity", () => {
  const record = buildNistCampaignRecord("dbkey")
  const parsed = parseNistCampaignRows([
    {
      cp_high: 1,
      cp_low: 0.838,
      passed: true,
      passes: 30,
      proportion: 1,
      proportion_min: 0.9355,
      proportion_passed: true,
      streams: 30,
      test: "monobit",
      uniformity_chi_square: 8.2,
      uniformity_p: 0.514,
      uniformity_passed: true,
    },
  ])
  const measured = attachNistCampaignResults(record, parsed)
  assert.equal(measured.status, "measured")
  assert.equal(measured.results[0].cpLow, 0.838)
  assert.equal(measured.results[0].uniformityP, 0.514)
})

void test("seeded modulo-bug injection fails every kept test", () => {
  const verdict = bridgeJson("nb.battery_bite()") as {
    buggy: { passed: boolean; failedTests: string[]; tests: number }
    control: { passed: boolean; failedTests: string[]; tests: number }
  }
  assert.equal(verdict.control.tests, 9)
  assert.equal(verdict.control.passed, true)
  assert.equal(verdict.buggy.tests, 9)
  assert.equal(verdict.buggy.passed, false)
  assert.deepEqual(
    [...verdict.buggy.failedTests].toSorted(),
    [...NIST_KEPT_TESTS].toSorted()
  )
})

void test("bite sensitivity curve justifies 25K-bit streams", () => {
  const curve = bridgeJson("nb.battery_sensitivity()") as Record<
    string,
    { buggyFailed: number; buggyTests: number }
  >
  const sizes = Object.keys(curve)
    .map(Number)
    .toSorted((a, b) => a - b)
  assert.ok(sizes.length >= 2)
  let previous = -1
  for (const size of sizes) {
    const row = curve[String(size)]
    assert.equal(row.buggyTests, 9)
    assert.ok(row.buggyFailed >= previous)
    previous = row.buggyFailed
  }
  assert.equal(curve[String(25_000)].buggyFailed, 9)
})
