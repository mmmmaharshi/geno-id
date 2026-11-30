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
  clopperPearson,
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

void test("clopper-pearson interval matches the textbook 30/30 and 29/30 cases", () => {
  const perfect = clopperPearson(30, 30)
  assert.ok(perfect.low > 0.8 && perfect.low < 0.9)
  assert.equal(perfect.high, 1)
  const oneMiss = clopperPearson(29, 30)
  assert.ok(oneMiss.low > 0.7 && oneMiss.low < oneMiss.proportion)
  assert.ok(oneMiss.proportion < oneMiss.high && oneMiss.high <= 1)
})

void test("triage keeps the frequency family and names every dropped test", () => {
  for (const kept of [
    "monobit",
    "block_frequency",
    "run_test",
    "approx_entropy",
    "overlapping",
    "cumulative_sums",
  ]) {
    assert.ok(
      NIST_KEPT_TESTS.some((name) => name.includes(kept)),
      `kept battery covers ${kept}`
    )
  }
  for (const dropped of [
    "matrix_rank",
    "spectral",
    "universal",
    "linear_complexity",
    "random_excursions",
  ]) {
    assert.ok(
      NIST_DROPPED_TESTS.some((name) => name.includes(dropped)),
      `dropped coverage names ${dropped}`
    )
  }
  assert.equal(
    new Set([...NIST_KEPT_TESTS, ...NIST_DROPPED_TESTS]).size,
    NIST_KEPT_TESTS.length + NIST_DROPPED_TESTS.length
  )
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

void test("seeded modulo-bug injection FAILs the reduced battery", () => {
  const out = loadBridge(
    "import json; print(json.dumps(nb.fast_battery_bite()))"
  )
  const verdict = JSON.parse(out) as {
    buggy: { passed: boolean; failedTests: string[] }
    control: { passed: boolean }
  }
  assert.equal(verdict.control.passed, true)
  assert.equal(verdict.buggy.passed, false)
  assert.ok(verdict.buggy.failedTests.length > 0)
})
