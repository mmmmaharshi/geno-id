/// <reference types="node" />

import assert from "node:assert/strict"
import path from "node:path"
import { test } from "node:test"

import {
  NIST_WITHDRAWN_LIMITATION,
  SAMPLE_DEFINITIONS,
  buildSuiteEvidence,
  classifyExternalSuite,
  classifyRejectionCell,
  freeMaskForLayout,
  holmBonferroni,
  isThroughputRecord,
  parseDieharderResultsMd,
  parsePractrandTable,
  parseTestu01Summary,
  unavailableReason,
} from "./stats-evidence-core.ts"

const nullValue: null = JSON.parse("null") as null

const root = path.resolve(import.meta.dirname, "..", "..")

void test("holmBonferroni adjusts p-values and reports rejections", () => {
  const result = holmBonferroni(
    [
      { name: "monobit", p: 0.001 },

      { name: "runs", p: 0.04 },

      { name: "chi-square", p: 0.9 },
    ],

    0.05
  )

  assert.equal(result.method, "holm-bonferroni")

  assert.equal(result.alpha, 0.05)

  assert.equal(result.entries.length, 3)

  const monobit = result.entries.find((entry) => entry.name === "monobit")

  assert.ok(monobit)

  assert.equal(monobit.adjusted, 0.003)

  assert.equal(monobit.reject, true)

  const runs = result.entries.find((entry) => entry.name === "runs")

  assert.ok(runs)

  assert.equal(runs.adjusted, 0.08)

  assert.equal(runs.reject, false)

  assert.deepEqual(result.rejected, ["monobit"])
})

void test("classifyRejectionCell keeps measured and analytical values separate", () => {
  const measured = classifyRejectionCell({
    allowedSize: 128,

    density: 0.5,

    genoNsPerId: 120,

    genoRepairsPerId: 1,

    k: 1,

    rejectionNsPerId: 260,

    rejectionTrialsMeasured: true,

    rejectionTrialsPerId: 2.1,

    speedupVsGeno: 2.1,
  })

  assert.equal(measured.basis, "measured")

  assert.equal(measured.measuredTrialsPerId, 2.1)

  assert.equal(measured.measuredNsPerId, 260)

  assert.equal(measured.analyticalExpectedTrialsPerId, nullValue)

  assert.equal(measured.extrapolatedNsPerId, nullValue)

  const analytical = classifyRejectionCell({
    allowedSize: 4,

    density: 0.00390625,

    genoNsPerId: 700,

    genoRepairsPerId: 6,

    k: 6,

    rejectionNsPerId: nullValue,

    rejectionTrialsMeasured: false,

    rejectionTrialsPerId: 2.815e14,

    speedupVsGeno: 4.7e13,
  })

  assert.equal(analytical.basis, "analytical")

  assert.equal(analytical.measuredTrialsPerId, nullValue)

  assert.equal(analytical.measuredNsPerId, nullValue)

  assert.equal(analytical.analyticalExpectedTrialsPerId, 2.815e14)

  assert.equal(analytical.extrapolatedNsPerId, 700 * 2.815e14)

  assert.equal(analytical.genoRepairsPerId, 6)

  assert.equal(analytical.genoNsPerId, 700)

  assert.equal(analytical.speedupVsGeno, 4.7e13)
})

void test("classifyRejectionCell rejects an analytical cell that reports wall-clock time", () => {
  assert.throws(
    () =>
      classifyRejectionCell({
        allowedSize: 2,

        density: 0.015625,

        genoNsPerId: 700,

        genoRepairsPerId: 6,

        k: 6,

        rejectionNsPerId: 1234,

        rejectionTrialsMeasured: false,

        rejectionTrialsPerId: 4.096e6,

        speedupVsGeno: 100,
      }),

    /analytical cell cannot report measured runtime/u
  )
})

void test("buildSuiteEvidence requires p-values for measured suites", () => {
  assert.throws(
    () =>
      buildSuiteEvidence({
        generationPlan: "compiled-direct-v8",

        pValues: [],

        sampleBits: 0,

        status: "measured",

        suite: "in-house",
      }),

    /measured suite requires sample bits and p-values/u
  )
})

void test("buildSuiteEvidence records unavailable suites as limited results", () => {
  const suite = buildSuiteEvidence({
    generationPlan: nullValue,

    limitations: ["practrand is not installed on this machine"],

    pValues: [],

    sampleBits: nullValue,

    status: "unavailable",

    suite: "practrand",
  })

  assert.equal(suite.status, "unavailable")

  assert.equal(suite.generationPlan, nullValue)

  assert.equal(suite.limitations.length, 1)
})

void test("buildSuiteEvidence requires a limitation for an unavailable suite", () => {
  assert.throws(
    () =>
      buildSuiteEvidence({
        generationPlan: nullValue,

        pValues: [],

        sampleBits: nullValue,

        status: "unavailable",

        suite: "testu01",
      }),

    /unavailable suite requires a limitation/u
  )
})

void test("holmBonferroni stops at the first failure and rejects no later hypothesis", () => {
  const result = holmBonferroni(
    [
      { name: "first", p: 0.001 },

      { name: "fails-here", p: 0.02 },

      { name: "later", p: 0.021 },

      { name: "largest", p: 0.9 },
    ],

    0.05
  )

  assert.deepEqual(result.rejected, ["first"])

  const failsHere = result.entries.find((entry) => entry.name === "fails-here")

  assert.ok(failsHere)

  assert.equal(failsHere.reject, false)

  const later = result.entries.find((entry) => entry.name === "later")

  assert.ok(later)

  assert.equal(later.reject, false)
})

void test("freeMaskForLayout marks only random payload bits as free", () => {
  const mask = freeMaskForLayout([
    { length: 8, start: 0, type: "random" },

    { length: 8, start: 8, type: "counter" },

    { length: 4, start: 16, type: "random" },
  ])

  assert.equal(mask[0], 0xff)

  assert.equal(mask[1], 0x00)

  assert.equal(mask[2], 0xf0)

  assert.equal(mask[3], 0x00)
})

void test("SAMPLE_DEFINITIONS pins collision, uniformity, and battery sample sizes", () => {
  assert.equal(SAMPLE_DEFINITIONS.collision.ids, 2_000_000)

  assert.equal(SAMPLE_DEFINITIONS.uniformity.ids, 50_000)

  assert.ok(SAMPLE_DEFINITIONS.in_house.ids > 0)

  for (const definition of Object.values(SAMPLE_DEFINITIONS)) {
    assert.ok(Number.isInteger(definition.ids) && definition.ids > 0)

    assert.ok(definition.seedPolicy.length > 0)
  }
})

void test("classifyExternalSuite reports a missing archive as unavailable, not external", () => {
  const result = classifyExternalSuite({
    archivedArtifact: "results/statistics/genoid-no-such-artifact.txt",

    pinnedLimitations: ["modern suite"],

    runner: "src/scripts/run-practrand.ts",

    suite: "practrand",

    tool: "practrand",
  })

  assert.equal(result.status, "unavailable")

  assert.equal(result.source, "src/scripts/run-practrand.ts")

  assert.ok(
    result.limitations.some((entry) =>
      entry.includes("results/statistics/genoid-no-such-artifact.txt")
    )
  )
})

void test("classifyExternalSuite names the missing tool instead of printing null", () => {
  const result = classifyExternalSuite({
    archivedArtifact: "results/statistics/genoid-no-such-artifact.txt",

    pinnedLimitations: [],

    runner: "src/scripts/run-practrand.ts",

    suite: "practrand",

    tool: nullValue,

    toolName: "practrand",
  })

  assert.equal(result.status, "unavailable")

  assert.ok(
    result.limitations.some((entry) =>
      entry.includes("practrand is not installed")
    ),

    `expected the tool to be named, got ${JSON.stringify(result.limitations)}`
  )

  assert.ok(
    !result.limitations.some((entry) => entry.includes("null")),

    `no limitation may render a null tool name, got ${JSON.stringify(result.limitations)}`
  )
})

void test("buildSuiteEvidence states pass counts beside the p-values", () => {
  const mixed = buildSuiteEvidence({
    generationPlan: "compiled-direct-v8",

    pValues: [
      { name: "monobit", p: 0.001 },

      { name: "runs", p: 0.04 },

      { name: "chi-square", p: 0.9 },
    ],

    sampleBits: 10_000_000,

    status: "measured",

    suite: "in-house",
  })

  assert.equal(mixed.total, 3)

  assert.equal(mixed.passed, 2)

  const clean = buildSuiteEvidence({
    generationPlan: "compiled-direct-v8",

    pValues: [
      { name: "monobit", p: 0.4 },

      { name: "runs", p: 0.5 },
    ],

    sampleBits: 10_000_000,

    status: "measured",

    suite: "in-house",
  })

  assert.equal(clean.total, 2)

  assert.equal(clean.passed, 2)

  const missing = buildSuiteEvidence({
    generationPlan: nullValue,

    limitations: ["practrand is not installed on this machine"],

    pValues: [],

    sampleBits: nullValue,

    status: "unavailable",

    suite: "practrand",
  })

  assert.equal(missing.total, 0)

  assert.equal(missing.passed, nullValue)
})

void test("buildSuiteEvidence refuses throughput records in the randomness family", () => {
  assert.throws(
    () =>
      buildSuiteEvidence({
        generationPlan: "compiled-direct-v8",
        pValues: [{ name: "genoid-v8 welchP", p: 0.04 }],
        sampleBits: 10_000_000,
        status: "measured",
        suite: "in-house",
      }),
    /throughput record.*randomness family/u
  )
})

void test("isThroughputRecord keeps bare randomness p-values out of throughput", () => {
  assert.equal(
    isThroughputRecord({
      name: "genoid-v8",
      opsPerSec: 1_700_000,
      welchP: 0.04,
    }),
    true
  )
  assert.equal(isThroughputRecord({ name: "monobit", p: 0.04 }), false)
  assert.equal(isThroughputRecord({ name: "genoid-v8", welchP: 0.04 }), false)
})

void test("classifyExternalSuite reports a repo-relative source, not a machine-specific path", () => {
  const result = classifyExternalSuite({
    archivedArtifact: path.join(root, "results", "dieharder-results.md"),

    pinnedLimitations: [],

    runner: "src/scripts/run-dieharder.ts",

    sourceLabel: "results/dieharder-results.md",

    suite: "dieharder",

    tool: "dieharder",
  })

  assert.equal(result.status, "external")

  assert.equal(result.source, "results/dieharder-results.md")
})

void test("NIST withdrawn limitation is worded as legacy sanity check, not certification", () => {
  assert.match(NIST_WITHDRAWN_LIMITATION, /withdrawn/iu)

  assert.match(NIST_WITHDRAWN_LIMITATION, /legacy sanity check/iu)

  assert.match(NIST_WITHDRAWN_LIMITATION, /not certification/iu)
})

void test("holm stays in the in-house family: external p-values keep native verdicts", () => {
  const external = buildSuiteEvidence({
    generationPlan: nullValue,

    limitations: ["curated subset, not the full battery"],

    pValues: [
      { name: "frequency", p: 0.001 },

      { name: "runs", p: 0.4 },
    ],

    sampleBits: nullValue,

    source: "results/nist-sp800-22-results.json",

    status: "external",

    suite: "nist-sp800-22",
  })

  assert.equal(external.multipleTesting, nullValue)

  assert.equal(external.pValues.length, 2)
})

void test("parseDieharderResultsMd reads p-values and names failures", () => {
  const parsed = parseDieharderResultsMd(
    [
      "| Generator | Test | p-value (trial 0) | Assessment | Trials |",
      "|---|---|---:|---|---|",
      "| v4 | diehard_birthdays | 0.77903112 | PASSED | 5/5 |",
      "| v4 | diehard_runs | 0.00000001 | FAILED | 5/5 |",
    ].join("\n")
  )

  assert.equal(parsed.pValues.length, 2)
  assert.deepEqual(parsed.failures, ["v4 diehard_runs"])
})

void test("unavailableReason reads the stub marker so a stub file is not external", () => {
  assert.equal(
    unavailableReason(
      "## TestU01 1.2.3 (unavailable: local build missing)\nbody"
    ),
    "unavailable: local build missing"
  )
  assert.equal(
    unavailableReason("## PractRand 0.96 (100M bit cap)\nbody"),
    null
  )
})

void test("parsePractrandTable reads the runner markdown table", () => {
  const parsed = parsePractrandTable(
    [
      "| Generator | Test | p-value | Assessed p-value | Verdict |",
      "|---|---|---:|---:|---|",
      "| genoid | BCFN(2+0,13-7U) | 0.149 | 0.149 | normal |",
      "| genoid | odd one | 0.00021 | 0.00021 | normalish |",
      "| genoid | bad one | 0.00001 | 0.00001 | unusual |",
      "| genoid | (no parsable results) | — | — | UNPARSED |",
    ].join("\n")
  )

  assert.equal(parsed.pValues.length, 3)
  assert.deepEqual(parsed.failures, ["genoid bad one"])
  assert.deepEqual(parsed.unassessed, ["genoid odd one"])
})

void test("parseTestu01Summary names every failing test", () => {
  const parsed = parseTestu01Summary(
    [
      " The following tests gave p-values outside [0.001, 0.9990]:",
      " (eps  means a value < 1.0e-300):",
      " ----------------------------------------------",
      "  1  BirthdaySpacings                 eps",
      "  7  WeightDistrib                  1.8e-11",
      " ----------------------------------------------",
      " All other tests were passed",
    ].join("\n")
  )

  assert.deepEqual(parsed.failures, ["BirthdaySpacings", "WeightDistrib"])
  assert.equal(parsed.pValues.length, 2)
  assert.equal(parsed.pValues[0].p, 0)
})

void test("throughput family stays separate: welch p-values get no in-house holm", () => {
  const external = buildSuiteEvidence({
    generationPlan: nullValue,

    limitations: ["separate throughput family"],

    pValues: [
      { name: "geno-vs-v4", p: 0.0001 },

      { name: "geno-vs-v7", p: 0.6 },
    ],

    sampleBits: nullValue,

    source: "results/all-results.json",

    status: "external",

    suite: "dieharder",
  })

  assert.equal(external.multipleTesting, nullValue)

  const inHouse = buildSuiteEvidence({
    generationPlan: "compiled-direct-v8",

    limitations: [],

    pValues: [{ name: "monobit", p: 0.5 }],

    sampleBits: 24_400_000,

    status: "measured",

    suite: "in-house",
  })

  assert.equal(inHouse.multipleTesting?.alpha, 0.05)

  assert.deepEqual(inHouse.multipleTesting?.rejected, [])
})
