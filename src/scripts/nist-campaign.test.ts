import assert from "node:assert/strict"
import { test } from "node:test"

import {
  FROZEN_LAYOUTS,
  NIST_CAMPAIGN_ALPHA,
  NIST_CAMPAIGN_BITS_PER_STREAM,
  NIST_CAMPAIGN_STREAMS,
  SEEDED_STREAM_SEEDS,
  attachNistCampaignResults,
  buildNistCampaignRecord,
  parseNistCampaignRows,
} from "./stats-evidence-core.ts"

void test("NIST 100-stream campaign pins streams, bits, and alpha", () => {
  assert.equal(NIST_CAMPAIGN_STREAMS, 100)
  assert.equal(NIST_CAMPAIGN_BITS_PER_STREAM, 1_000_000)
  assert.equal(NIST_CAMPAIGN_ALPHA, 0.01)
})

void test("seed plan freezes 100 distinct u32 seeds, first ten unchanged", () => {
  assert.equal(SEEDED_STREAM_SEEDS.length, 100)
  assert.deepEqual(
    SEEDED_STREAM_SEEDS.slice(0, 10),
    [
      0x24_3f_6a_88, 0x85_a3_08_d3, 0x13_19_8a_2e, 0x03_70_73_44, 0xa4_09_38_22,
      0x29_9f_31_d0, 0x08_2e_fa_98, 0xec_4e_6c_89, 0x45_28_21_e6, 0x38_d0_13_77,
    ]
  )
  for (const seed of SEEDED_STREAM_SEEDS) {
    assert.ok(Number.isInteger(seed) && seed >= 0 && seed < 4_294_967_296)
  }
  assert.equal(new Set(SEEDED_STREAM_SEEDS).size, 100)
})

void test("campaign results attach per-test proportion plus uniformity to the record", () => {
  const record = buildNistCampaignRecord("dbkey")
  const measured = attachNistCampaignResults(record, [
    {
      passed: true,
      passes: 99,
      proportion: 0.99,
      proportionMin: 0.9602,
      proportionPassed: true,
      streams: 100,
      test: "monobit",
      uniformityChiSquare: 8.2,
      uniformityP: 0.514,
      uniformityPassed: true,
    },
  ])
  assert.equal(measured.status, "measured")
  assert.equal(measured.results.length, 1)
  assert.equal(measured.results[0].test, "monobit")
  assert.equal(measured.results[0].proportion, 0.99)
  assert.equal(measured.results[0].uniformityP, 0.514)
  assert.equal(measured.results[0].passed, true)
})

void test("campaign rows parse the bridge --campaign --json shape", () => {
  const record = buildNistCampaignRecord("dbkey")
  const parsed = parseNistCampaignRows([
    {
      passed: true,
      passes: 99,
      proportion: 0.99,
      proportion_min: 0.9602,
      proportion_passed: true,
      streams: 100,
      test: "monobit",
      uniformity_chi_square: 8.2,
      uniformity_p: 0.514,
      uniformity_passed: true,
    },
  ])
  const measured = attachNistCampaignResults(record, parsed)
  assert.equal(measured.status, "measured")
  assert.equal(measured.results[0].proportionMin, 0.9602)
  assert.equal(measured.results[0].uniformityChiSquare, 8.2)
})

void test("campaign record pins one layout to 100 streams of 1M bits", () => {
  for (const layout of FROZEN_LAYOUTS) {
    const record = buildNistCampaignRecord(layout)
    assert.equal(record.layout, layout)
    assert.equal(record.streams, 100)
    assert.equal(record.bitsPerStream, 1_000_000)
    assert.equal(record.totalBits, 100_000_000)
    assert.equal(record.alpha, 0.01)
    assert.equal(record.seeds.length, 100)
  }
})
