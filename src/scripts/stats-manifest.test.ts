/// <reference types="node" />

import assert from "node:assert/strict"
import { existsSync, readFileSync } from "node:fs"
import path from "node:path"
import { test } from "node:test"

import {
  FROZEN_BITS_PER_SUITE,
  FROZEN_LAYOUTS,
  NIST_CAMPAIGN_ALPHA,
  NIST_CAMPAIGN_BITS_PER_STREAM,
  NIST_CAMPAIGN_STREAMS,
  NIST_PROPORTION_MIN_AT_BAR,
  NIST_PROPORTION_MIN_AT_CAMPAIGN,
  NIST_STREAM_BAR,
  SEEDED_STREAM_SEEDS,
  UNSEEDED_ARM_LABEL,
  nistProportionMinimum,
  parseNistCampaignRows,
} from "./stats-evidence-core.ts"
import { verifyEvidenceTree } from "./verify-evidence-core.ts"

const root = path.resolve(import.meta.dirname, "..", "..")

const manifestPath = path.join(root, "results", "artifact-manifest.json")

const evidencePath = path.join(root, "results", "statistics-evidence.json")

const manifest = JSON.parse(readFileSync(manifestPath, "utf8")) as {
  package_version: string
  artifacts: Record<string, { artifact: string; command: string }>
}

const evidence = JSON.parse(readFileSync(evidencePath, "utf8")) as {
  seedPlan: { seeds: number[]; unseededArm: string }
  samplePlan: Record<string, Record<string, number>>
  nistCampaign: {
    status: string
    library: { name: string; version: string }
    limitation: string
    streamBar: number
    campaignStreams: number
    streamBarComparison?: {
      atCampaignStreams: { streams: number; proportionMin: number }
      atStreamBar: { streams: number; proportionMin: number }
      note: string
    }
    layouts: Record<
      string,
      {
        status: string
        streams: number
        bitsPerStream: number
        alpha: number
        seeds: number[]
        results: {
          test: string
          streams: number
          passes: number
          proportion: number
          proportionMin: number
          proportionPassed: boolean
          cpLow: number
          cpHigh: number
          uniformityChiSquare: number
          uniformityP: number
          uniformityPassed: boolean
          passed: boolean
        }[]
      }
    >
  }
  suites: {
    suite: string
    status: string
    limitations: string[]
    sampleBits: number | null
    pValues: { name: string; p: number }[]
  }[]
}

const NEW_ENTRIES = [
  "sec_seed_plan",
  "sec_sample_plan",
  "sec_nist_campaign",
  "sec_nist_fast_campaign",
  "sec_heavy_suites",
] as const

void test("manifest maps seed plan, sample plan, campaign, heavy suites", () => {
  for (const id of NEW_ENTRIES) {
    const entry = manifest.artifacts[id]

    assert.ok(entry !== undefined, `manifest entry ${id} exists`)

    assert.ok(
      typeof entry.artifact === "string" && entry.artifact.length > 0,
      `${id} names its artifact`
    )

    assert.ok(
      typeof entry.command === "string" && entry.command.length > 0,
      `${id} names its generating command`
    )
  }
})

void test("every newly mapped artifact exists on disk", () => {
  for (const id of NEW_ENTRIES) {
    assert.ok(
      manifest.artifacts[id] !== undefined,
      `manifest entry ${id} exists`
    )
  }
  const picked: Record<string, { artifact: string }> = {}
  for (const id of NEW_ENTRIES) {
    picked[id] = manifest.artifacts[id]
  }
  const result = verifyEvidenceTree(
    { artifacts: picked, package_version: manifest.package_version },
    root
  )
  assert.deepEqual(result.missing, [])
})

void test("seed plan freezes 100 distinct u32 seeds and one unseeded arm", () => {
  assert.equal(evidence.seedPlan.seeds.length, SEEDED_STREAM_SEEDS.length)
  assert.deepEqual(evidence.seedPlan.seeds, [...SEEDED_STREAM_SEEDS])
  assert.equal(new Set(evidence.seedPlan.seeds).size, 100)
  assert.equal(evidence.seedPlan.unseededArm, UNSEEDED_ARM_LABEL)
})

void test("sample plan is frozen and identical across layouts", () => {
  for (const layout of FROZEN_LAYOUTS) {
    assert.deepEqual(evidence.samplePlan[layout], { ...FROZEN_BITS_PER_SUITE })
  }
})

void test("NIST campaign record pins 30 streams of 1M bits per layout", () => {
  assert.equal(evidence.nistCampaign.status, "measured")
  assert.equal(evidence.nistCampaign.library.name, "nist80022")
  assert.ok(/^[0-9]+[.][0-9]+/u.test(evidence.nistCampaign.library.version))
  assert.match(evidence.nistCampaign.limitation, /withdrawn/iu)
  assert.equal(evidence.nistCampaign.streamBar, NIST_STREAM_BAR)
  assert.equal(evidence.nistCampaign.campaignStreams, NIST_CAMPAIGN_STREAMS)
  for (const layout of FROZEN_LAYOUTS) {
    const record = evidence.nistCampaign.layouts[layout]
    assert.ok(record !== undefined, `campaign record covers ${layout}`)
    assert.equal(record.status, "measured")
    assert.equal(record.streams, NIST_CAMPAIGN_STREAMS)
    assert.equal(record.bitsPerStream, NIST_CAMPAIGN_BITS_PER_STREAM)
    assert.equal(record.alpha, NIST_CAMPAIGN_ALPHA)
    assert.equal(record.seeds.length, NIST_CAMPAIGN_STREAMS)
    assert.ok(record.results.length > 0, `${layout} reports per-test rows`)
    for (const row of record.results) {
      assert.equal(row.streams, NIST_CAMPAIGN_STREAMS)
      assert.ok(row.proportion >= 0 && row.proportion <= 1)
      assert.ok(row.cpLow <= row.proportion && row.proportion <= row.cpHigh)
      assert.ok(row.cpLow >= 0 && row.cpHigh <= 1)
      assert.ok(row.uniformityP >= 0 && row.uniformityP <= 1)
      assert.equal(row.passed, row.proportionPassed && row.uniformityPassed)
    }
  }
})

void test("nist campaign records the 30-vs-100 stream-bar comparison", () => {
  const comparison = evidence.nistCampaign.streamBarComparison

  assert.ok(comparison !== undefined, "evidence pins the stream-bar comparison")

  assert.equal(comparison.atCampaignStreams.streams, NIST_CAMPAIGN_STREAMS)

  assert.equal(comparison.atStreamBar.streams, NIST_STREAM_BAR)

  assert.ok(
    Math.abs(
      comparison.atCampaignStreams.proportionMin -
        NIST_PROPORTION_MIN_AT_CAMPAIGN
    ) < 1e-12
  )

  assert.ok(
    Math.abs(
      comparison.atStreamBar.proportionMin - NIST_PROPORTION_MIN_AT_BAR
    ) < 1e-12
  )

  assert.ok(
    Math.abs(
      comparison.atCampaignStreams.proportionMin -
        nistProportionMinimum(30, NIST_CAMPAIGN_ALPHA)
    ) < 1e-12
  )

  assert.ok(
    comparison.atStreamBar.proportionMin >
      comparison.atCampaignStreams.proportionMin
  )

  assert.match(evidence.nistCampaign.limitation, /withdrawn/iu)

  assert.match(comparison.note, /withdrawn|below.*bar|sanity check/iu)
})

void test("fast-campaign raw rows back the evidence record", () => {
  const fastPath = path.join(root, "results", "nist-fast-campaign.json")
  const fast = JSON.parse(readFileSync(fastPath, "utf8")) as {
    layouts: Record<string, { campaign: Record<string, unknown>[] }>
  }
  for (const layout of FROZEN_LAYOUTS) {
    const campaign: unknown = fast.layouts[layout]?.campaign
    assert.ok(Array.isArray(campaign), `${layout} has raw campaign rows`)
    const rows = campaign as Record<string, unknown>[]
    const expected = parseNistCampaignRows(rows).toSorted((a, b) =>
      a.test < b.test ? -1 : 1
    )
    const actual = evidence.nistCampaign.layouts[layout].results.toSorted(
      (a, b) => (a.test < b.test ? -1 : 1)
    )
    assert.deepEqual(actual, expected)
  }
})

void test("heavy suites: dieharder, practrand, and testu01 measured, nist external", () => {
  const byName = new Map(evidence.suites.map((s) => [s.suite, s]))
  const dieharder = byName.get("dieharder")
  assert.ok(dieharder !== undefined)
  assert.equal(dieharder.status, "measured")
  assert.equal(dieharder.pValues.length, 152)
  assert.equal(dieharder.sampleBits, FROZEN_BITS_PER_SUITE.dieharder)
  assert.ok(existsSync(path.join(root, "results", "dieharder-results.md")))
  for (const suite of ["practrand", "testu01"]) {
    const entry = byName.get(suite)
    assert.ok(entry !== undefined, `${suite} is recorded`)
    assert.equal(entry.status, "measured")
    assert.ok(entry.pValues.length > 0, `${suite} reports p-values`)
    assert.equal(
      entry.sampleBits,
      FROZEN_BITS_PER_SUITE[suite as "practrand" | "testu01"]
    )
    assert.ok(entry.limitations.length > 0, `${suite} states limits`)
  }
  const testu01 = byName.get("testu01")
  assert.ok(
    testu01 !== undefined &&
      testu01.limitations.some((entry) => entry.includes("FAILED")),
    "testu01 names its wrap-region failures"
  )
  const nist = byName.get("nist-sp800-22")
  assert.ok(nist !== undefined && nist.status === "external")
  assert.ok(existsSync(path.join(root, "src", "scripts", "run-practrand.ts")))
  assert.ok(existsSync(path.join(root, "src", "scripts", "run-testu01.sh")))
})
