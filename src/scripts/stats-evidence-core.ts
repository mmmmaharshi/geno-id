import { existsSync } from "node:fs"

import {
  andBits,
  orBits,
  shiftLeftBits,
  shiftRightBits,
} from "../shared/bitwise.ts"
import { nullValue, undefinedValue } from "./shared/runtime-values.ts"

export type StatisticalSuite =
  | "in-house"
  | "nist-sp800-22"
  | "dieharder"
  | "practrand"
  | "testu01"

export type SuiteStatus = "measured" | "external" | "unavailable"

export const NIST_WITHDRAWN_LIMITATION =
  "SP 800-22 is withdrawn; results are a legacy sanity check only, not certification."

export interface PValueEntry {
  name: string

  p: number
}

export interface AdjustedPValue extends PValueEntry {
  adjusted: number

  threshold: number

  reject: boolean
}

export interface MultipleTestingResult {
  method: "holm-bonferroni"

  alpha: number

  entries: AdjustedPValue[]

  rejected: string[]
}

export const isThroughputRecord = (
  x: unknown
): x is { name: string; opsPerSec: number; welchP: number } => {
  if (x === nullValue || typeof x !== "object" || Array.isArray(x)) {
    return false
  }

  const r = x as Record<string, unknown>

  return (
    typeof r.welchP === "number" &&
    typeof r.name === "string" &&
    typeof r.opsPerSec === "number"
  )
}

export const assertRandomnessFamily = (
  entries: readonly PValueEntry[]
): void => {
  for (const entry of entries) {
    if (/welch|throughput|opsPerSec/iu.test(entry.name)) {
      throw new Error(
        `throughput record "${entry.name}" cannot land in the randomness family`
      )
    }
  }
}

export const holmBonferroni = (
  entries: readonly PValueEntry[],
  alpha = 0.05
): MultipleTestingResult => {
  const sorted = entries.toSorted((left, right) => left.p - right.p)

  const total = sorted.length

  let running = 0

  let stopped = false

  const adjusted = sorted.map((entry, index) => {
    running = Math.max(running, Math.min(1, entry.p * (total - index)))

    const threshold = alpha / (total - index)

    if (!stopped && entry.p > threshold) {
      stopped = true
    }

    return Object.fromEntries([
      ["name", entry.name],

      ["p", entry.p],

      ["adjusted", running],

      ["reject", !stopped],

      ["threshold", threshold],
    ]) as AdjustedPValue
  })

  return {
    alpha,

    entries: adjusted,

    method: "holm-bonferroni",

    rejected: adjusted
      .filter((entry) => entry.reject)
      .map((entry) => entry.name),
  }
}

export interface RejectionCellInput {
  k: number

  allowedSize: number

  density: number

  genoRepairsPerId: number

  genoNsPerId: number

  rejectionTrialsPerId: number

  rejectionTrialsMeasured: boolean

  rejectionNsPerId: number | null

  speedupVsGeno: number
}

export interface RejectionCellEvidence {
  k: number

  allowedSize: number

  density: number

  basis: "measured" | "analytical"

  genoRepairsPerId: number

  genoNsPerId: number

  measuredTrialsPerId: number | null

  measuredNsPerId: number | null

  analyticalExpectedTrialsPerId: number | null

  extrapolatedNsPerId: number | null

  speedupVsGeno: number
}

export const classifyRejectionCell = (
  cell: RejectionCellInput
): RejectionCellEvidence => {
  if (!cell.rejectionTrialsMeasured && cell.rejectionNsPerId !== nullValue) {
    throw new Error("analytical cell cannot report measured runtime")
  }

  let basis: "measured" | "analytical" = "analytical"

  if (cell.rejectionTrialsMeasured) {
    basis = "measured"
  }

  let analyticalExpectedTrialsPerId: number | null = nullValue

  let extrapolatedNsPerId: number | null = nullValue

  let measuredNsPerId: number | null = nullValue

  let measuredTrialsPerId: number | null = nullValue

  if (basis === "analytical") {
    analyticalExpectedTrialsPerId = cell.rejectionTrialsPerId

    extrapolatedNsPerId = cell.genoNsPerId * cell.rejectionTrialsPerId
  } else {
    measuredNsPerId = cell.rejectionNsPerId

    measuredTrialsPerId = cell.rejectionTrialsPerId
  }

  return {
    allowedSize: cell.allowedSize,

    analyticalExpectedTrialsPerId,

    basis,

    density: cell.density,

    extrapolatedNsPerId,

    genoNsPerId: cell.genoNsPerId,

    genoRepairsPerId: cell.genoRepairsPerId,

    k: cell.k,

    measuredNsPerId,

    measuredTrialsPerId,

    speedupVsGeno: cell.speedupVsGeno,
  }
}

export const parseDieharderResultsMd = (
  md: string
): { pValues: PValueEntry[]; failures: string[] } => {
  const pValues: PValueEntry[] = []

  const failures: string[] = []

  for (const line of md.split("\n")) {
    const cells = line.split("|").map((s) => s.trim())

    if (
      cells.length < 6 ||
      cells[1] === "Generator" ||
      cells[1].startsWith("---")
    ) {
      continue
    }

    const p = Number(cells[3])

    if (!Number.isFinite(p) || p < 0 || p > 1) {
      continue
    }

    pValues.push({ name: `${cells[1]} ${cells[2]}`, p })

    if (/FAILED|REVERSED/iu.test(cells[4])) {
      failures.push(`${cells[1]} ${cells[2]}`)
    }
  }

  return { failures, pValues }
}

export const unavailableReason = (text: string): string | null => {
  const first = text.split("\n")[0] ?? ""

  const hit = /\(unavailable:[^)]*\)/iu.exec(first)

  if (hit) {
    return hit[0].slice(1, -1)
  }

  return null
}

export const parsePractrandTable = (
  md: string
): { pValues: PValueEntry[]; failures: string[]; unassessed: string[] } => {
  const pValues: PValueEntry[] = []

  const failures: string[] = []

  const unassessed: string[] = []

  for (const line of md.split("\n")) {
    const cells = line.split("|").map((s) => s.trim())

    if (
      cells.length < 7 ||
      cells[1] === "Generator" ||
      cells[1].startsWith("---")
    ) {
      continue
    }

    const p = Number(cells[3])

    if (!Number.isFinite(p) || p < 0 || p > 1) {
      continue
    }

    const name = `${cells[1]} ${cells[2]}`

    pValues.push({ name, p })

    if (/unusual|suspicious|fail/iu.test(cells[5])) {
      failures.push(name)
    } else if (!/\bnormal\b/iu.test(cells[5])) {
      unassessed.push(name)
    }
  }

  return { failures, pValues, unassessed }
}

export const parseTestu01Summary = (
  text: string
): { pValues: PValueEntry[]; failures: string[] } => {
  const pValues: PValueEntry[] = []

  const failures: string[] = []

  let inTable = false

  for (const line of text.split("\n")) {
    if (/p-values outside/u.test(line)) {
      inTable = true

      continue
    }

    if (!inTable) {
      continue
    }

    const row =
      /^\s*\d+\s+(?<name>\S(?:.*\S)?)\s+(?<p>eps1?|\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\s*$/u.exec(
        line
      )

    if (row?.groups) {
      const p = row.groups.p.startsWith("eps") ? 0 : Number(row.groups.p)

      pValues.push({ name: row.groups.name.trim(), p })

      failures.push(row.groups.name.trim())
    } else if (/^\s*-{5,}/u.test(line) || line.trim().length === 0) {
      continue
    } else if (/All other tests were passed/u.test(line)) {
      break
    }
  }

  return { failures, pValues }
}

export interface ExternalSuiteResult {
  status: "measured" | "external" | "unavailable"

  source: string | null

  pValues: PValueEntry[]

  limitations: string[]
}

export const classifyExternalSuite = (input: {
  suite: StatisticalSuite

  archivedArtifact: string

  /** Repo-relative label for the archived artifact; the archived path itself is machine-specific. */

  sourceLabel?: string

  runner: string

  tool: string | null

  /** Name of the tool, used when `tool` is null (the tool is not installed). */

  toolName?: string

  pinnedLimitations: readonly string[]
}): ExternalSuiteResult => {
  if (existsSync(input.archivedArtifact)) {
    return {
      limitations: [...input.pinnedLimitations],

      pValues: [],

      source: input.sourceLabel ?? input.archivedArtifact,

      status: "external",
    }
  }

  if (input.tool === nullValue) {
    return {
      limitations: [
        ...input.pinnedLimitations,

        `${input.toolName ?? input.suite} is not installed; install it and rerun to convert this to measured`,
      ],

      pValues: [],

      source: input.runner,

      status: "unavailable",
    }
  }

  return {
    limitations: [
      ...input.pinnedLimitations,

      `no archived output at ${input.archivedArtifact}; run ${input.runner} to produce it`,
    ],

    pValues: [],

    source: input.runner,

    status: "unavailable",
  }
}

export interface SuiteEvidenceInput {
  suite: StatisticalSuite

  status: SuiteStatus

  generationPlan: string | null

  sampleBits: number | null

  pValues: PValueEntry[]

  alpha?: number

  seed?: number | null

  seedReason?: string | null

  source?: string

  limitations?: string[]
}

export interface SuiteEvidence {
  suite: StatisticalSuite

  status: SuiteStatus

  generationPlan: string | null

  sampleBits: number | null

  seed: number | null

  seedReason: string | null

  source: string | null

  pValues: PValueEntry[]

  multipleTesting: MultipleTestingResult | null

  passed: number | null

  total: number

  limitations: string[]
}

export const buildSuiteEvidence = (
  input: SuiteEvidenceInput
): SuiteEvidence => {
  assertRandomnessFamily(input.pValues)

  const limitations = input.limitations ?? []

  if (
    input.status === "measured" &&
    (input.sampleBits === nullValue ||
      input.sampleBits === 0 ||
      input.pValues.length === 0)
  ) {
    throw new Error("measured suite requires sample bits and p-values")
  }

  if (input.status === "unavailable" && limitations.length === 0) {
    throw new Error("unavailable suite requires a limitation")
  }

  if (
    input.status === "external" &&
    (input.source === undefinedValue || input.source.length === 0)
  ) {
    throw new Error("external suite requires an artifact source")
  }

  let multipleTesting: MultipleTestingResult | null = nullValue

  let passed: number | null = nullValue

  if (input.suite === "in-house" && input.pValues.length > 0) {
    multipleTesting = holmBonferroni(input.pValues, input.alpha ?? 0.05)

    passed = input.pValues.length - multipleTesting.rejected.length
  }

  return {
    generationPlan: input.generationPlan,

    limitations,

    multipleTesting,

    passed,

    pValues: input.pValues,

    sampleBits: input.sampleBits,

    seed: input.seed ?? nullValue,

    total: input.pValues.length,

    seedReason: input.seedReason ?? nullValue,

    source: input.source ?? nullValue,

    status: input.status,

    suite: input.suite,
  }
}

export interface SampleDefinition {
  ids: number

  seedPolicy: string
}

export interface LayoutBitField {
  start: number

  length: number

  type: string
}

export const freeMaskForLayout = (
  fields: readonly LayoutBitField[]
): number[] => {
  const mask = Array.from<number>({ length: 16 }).fill(0)

  for (const field of fields) {
    if (field.type === "random") {
      for (let offset = 0; offset < field.length; offset += 1) {
        const position = field.start + offset

        const byte = shiftRightBits(position, 3)

        mask[byte] = orBits(
          mask[byte],
          shiftLeftBits(1, 7 - andBits(position, 7))
        )
      }
    }
  }

  return mask
}

export const SAMPLE_DEFINITIONS: Readonly<
  Record<"collision" | "uniformity" | "in_house", SampleDefinition>
> = {
  collision: {
    ids: 2_000_000,

    seedPolicy:
      "web-crypto CSPRNG, unseeded; the pinned sample size is the recorded definition",
  },

  in_house: {
    ids: 200_000,

    seedPolicy:
      "web-crypto CSPRNG, unseeded; the battery sample size is recorded per run",
  },

  uniformity: {
    ids: 50_000,

    seedPolicy:
      "web-crypto CSPRNG, unseeded; the pinned sample size is the recorded definition",
  },
}

export const FROZEN_LAYOUTS = [
  "dbkey",

  "multitenant",

  "eventsourcing",
] as const

export type FrozenLayout = (typeof FROZEN_LAYOUTS)[number]

export const FROZEN_SUITES = [
  "in-house",

  "nist-sp800-22",

  "dieharder",

  "practrand",

  "testu01",
] as const

export type FrozenSuite = (typeof FROZEN_SUITES)[number]

export const FROZEN_BITS_PER_SUITE: Readonly<Record<FrozenSuite, number>> = {
  dieharder: 100_000_000,

  "in-house": 10_000_000,

  "nist-sp800-22": 10_000_000,

  practrand: 100_000_000,

  testu01: 100_000_000,
}

export const SEEDED_STREAM_SEEDS: readonly number[] = [
  0x24_3f_6a_88,

  0x85_a3_08_d3,

  0x13_19_8a_2e,

  0x03_70_73_44,

  0xa4_09_38_22,

  0x29_9f_31_d0,

  0x08_2e_fa_98,

  0xec_4e_6c_89,

  0x45_28_21_e6,

  0x38_d0_13_77,

  0x5b_e0_36_b8,

  0x1b_1c_79_e4,

  0xac_df_d6_3c,

  0xea_fd_c2_5e,

  0x1a_00_f5_cb,

  0x4d_0e_87_12,

  0x06_65_c4_92,

  0x77_64_fb_fc,

  0x6e_e1_5a_e5,

  0x8c_28_4d_d3,

  0x82_7c_e7_92,

  0x4e_9e_6f_ed,

  0xe5_fc_76_d7,

  0x56_e8_52_44,

  0x1a_32_e3_67,

  0x3f_81_3a_95,

  0x43_01_93_95,

  0xd9_90_15_a5,

  0x31_20_b8_de,

  0xa9_aa_96_4f,

  0xf4_ff_6c_4a,

  0xc2_43_7c_3e,

  0xd0_0a_13_ea,

  0xe6_1b_22_7b,

  0xe3_bc_04_28,

  0x87_9b_ec_38,

  0x40_9a_0b_05,

  0x52_59_2a_2f,

  0xfb_40_dd_6e,

  0xa7_35_2e_7a,

  0xd9_80_c9_01,

  0xbf_76_03_80,

  0x7d_f7_14_df,

  0x26_c0_5d_09,

  0xbe_a4_6c_bd,

  0x0c_84_3b_62,

  0x5a_bf_ca_e9,

  0xd2_35_f7_6f,

  0xfa_f7_a6_29,

  0xd1_e9_79_c8,

  0x12_6e_16_9d,

  0x63_97_d6_85,

  0x44_29_41_ab,

  0xa1_b4_50_91,

  0x0b_34_73_46,

  0xf2_71_50_5d,

  0x5c_5b_51_42,

  0x27_54_86_02,

  0x9b_32_ce_b4,

  0xac_b4_69_17,

  0x9f_58_93_e8,

  0x2e_08_9b_09,

  0xd2_dd_d9_d7,

  0x82_d1_19_8e,

  0x2a_71_51_8b,

  0x7a_39_3e_db,

  0xfe_de_11_d4,

  0x3e_04_f6_58,

  0x23_91_f9_ff,

  0xfa_c2_52_87,

  0xd6_ef_de_8f,

  0xf9_94_92_35,

  0x33_96_d1_74,

  0x74_6d_f8_3a,

  0x20_72_42_9a,

  0x96_4b_80_9f,

  0xec_e8_2a_21,

  0x28_b3_17_fc,

  0x36_17_89_99,

  0x35_93_07_da,

  0xec_b6_cd_5e,

  0x7d_cd_9c_a6,

  0xd5_53_3f_09,

  0x13_0e_82_83,

  0x2b_27_0e_38,

  0x37_81_84_de,

  0x68_cf_f2_ef,

  0x1c_4a_ca_a8,

  0x56_3c_b4_83,

  0x66_cb_ee_14,

  0x7b_74_2c_d1,

  0x5a_4b_ca_d8,

  0x9d_47_55_af,

  0x00_96_94_90,

  0x18_db_45_97,

  0xa5_e6_a2_e9,

  0xc6_6f_29_9c,

  0xe1_e1_31_4f,

  0x7a_e7_e0_71,

  0x40_3e_06_ab,
]

export const UNSEEDED_ARM_LABEL = "os-csprng-unseeded"

export type StreamSource = "seeded-prng" | "os-csprng"

export interface StreamArm {
  arm: string

  seed: number | null

  source: StreamSource
}

export const buildArmPlan = (
  seeds: readonly number[] = SEEDED_STREAM_SEEDS
): StreamArm[] => [
  ...seeds.map((seed, index) => ({
    arm: `seeded-stream-${index}`,

    seed,

    source: "seeded-prng" as const,
  })),

  {
    arm: UNSEEDED_ARM_LABEL,

    seed: nullValue,

    source: "os-csprng" as const,
  },
]

export const FROZEN_SAMPLE_PLAN: Readonly<
  Record<FrozenLayout, Readonly<Record<FrozenSuite, number>>>
> = {
  dbkey: FROZEN_BITS_PER_SUITE,

  eventsourcing: FROZEN_BITS_PER_SUITE,

  multitenant: FROZEN_BITS_PER_SUITE,
}

// Fast campaign: 30 streams per layout. Smallest count with an interpretable
// exact Clopper-Pearson proportion interval per SP 800-22 section 4: a clean
// 30/30 run gives a two-sided 99% interval of [0.838, 1.000], and one Type-I
// miss (29/30) still clears the section 4 bar (0.9355). 30 is the standard
// CLT floor and cuts wall time ~3.3x versus 100. Below the 100-stream bar,
// so sanity check only, never certification.
export const NIST_CAMPAIGN_STREAMS = 30

export const NIST_CAMPAIGN_BITS_PER_STREAM = 1_000_000

export const NIST_CAMPAIGN_ALPHA = 0.01

// Exact two-sided Clopper-Pearson interval for a campaign pass proportion.
// Bisection on the binomial tail (100 rounds, far past double precision
// for n = 30); no scipy needed on the TS side of the seam.
const binomialCdf = (k: number, n: number, p: number): number => {
  if (p <= 0) {
    return 1
  }
  if (p >= 1) {
    return k >= n ? 1 : 0
  }
  let term = (1 - p) ** n
  let sum = term
  for (let i = 1; i <= k; i += 1) {
    term *= ((n - i + 1) / i) * (p / (1 - p))
    sum += term
  }
  return Math.min(1, sum)
}

export const clopperPearson = (
  passes: number,
  total: number,
  alpha: number = NIST_CAMPAIGN_ALPHA
): { low: number; high: number; proportion: number } => {
  if (!Number.isInteger(passes) || !Number.isInteger(total) || total <= 0) {
    throw new RangeError("clopperPearson needs a positive integer total")
  }
  const proportion = passes / total
  let low = 0
  let high = 1
  if (passes > 0) {
    let lo = 0
    let hi = 1
    for (let i = 0; i < 100; i += 1) {
      const mid = (lo + hi) / 2
      if (1 - binomialCdf(passes - 1, total, mid) > alpha / 2) {
        hi = mid
      } else {
        lo = mid
      }
    }
    low = (lo + hi) / 2
  }
  if (passes < total) {
    let lo = 0
    let hi = 1
    for (let i = 0; i < 100; i += 1) {
      const mid = (lo + hi) / 2
      if (binomialCdf(passes, total, mid) > alpha / 2) {
        lo = mid
      } else {
        hi = mid
      }
    }
    high = (lo + hi) / 2
  }
  return { high, low, proportion }
}

// Fast-battery triage. Bounded-draw bugs (naive x % bound, range-clamp
// endpoint masses) distort short-range bit frequencies, so the frequency
// family keeps full power at 1M-bit streams. The dropped tests probe
// global structure or need many excursion cycles; they pass even on badly
// biased bounded data, cost most of the wall time, and stay available via
// --full-battery for weekly runs. Serial(m=8) stays weekly-only as before.
export const NIST_KEPT_TESTS: readonly string[] = [
  "monobit_test",
  "block_frequency(m=128)",
  "run_test",
  "longest_one_block_test",
  "non_overlapping_test(B=000000001)",
  "overlapping_patterns_test(m=9)",
  "approx_entropy(m=2)",
  "cumulative_sums(forward)",
  "cumulative_sums(backward)",
]

export const NIST_DROPPED_TESTS: readonly string[] = [
  "binary_matrix_rank",
  "spectral_test",
  "universal",
  "linear_complexity",
  "random_excursions",
  "random_excursions_variant",
  "serial(m=8)",
]

export interface NistCampaignRecord {
  layout: FrozenLayout
  streams: number
  bitsPerStream: number
  totalBits: number
  alpha: number
  seeds: readonly number[]
}

export const buildNistCampaignRecord = (
  layout: FrozenLayout,
  seeds: readonly number[] = SEEDED_STREAM_SEEDS
): NistCampaignRecord => {
  if (!FROZEN_LAYOUTS.includes(layout)) {
    throw new Error(`unknown structured layout ${layout}`)
  }
  return {
    alpha: NIST_CAMPAIGN_ALPHA,
    bitsPerStream: NIST_CAMPAIGN_BITS_PER_STREAM,
    layout,
    seeds: [...seeds].slice(0, NIST_CAMPAIGN_STREAMS),
    streams: NIST_CAMPAIGN_STREAMS,
    totalBits: NIST_CAMPAIGN_STREAMS * NIST_CAMPAIGN_BITS_PER_STREAM,
  }
}

export interface NistCampaignTestRow {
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
}

export interface NistCampaignMeasuredRecord extends NistCampaignRecord {
  status: "measured"
  results: NistCampaignTestRow[]
}

export const attachNistCampaignResults = (
  record: NistCampaignRecord,
  results: readonly NistCampaignTestRow[]
): NistCampaignMeasuredRecord => {
  if (results.length === 0) {
    throw new Error(`campaign for ${record.layout} reports no test rows`)
  }
  for (const row of results) {
    if (row.streams !== NIST_CAMPAIGN_STREAMS) {
      throw new Error(
        `campaign row ${row.test} covers ${row.streams} streams, expected ${NIST_CAMPAIGN_STREAMS}`
      )
    }
  }
  return { ...record, results: [...results], status: "measured" }
}

export const parseNistCampaignRows = (
  rows: readonly Record<string, unknown>[]
): NistCampaignTestRow[] => {
  return rows.map((row, index) => {
    const stringAt = (key: string): string => {
      if (typeof row[key] !== "string") {
        throw new Error(`campaign row ${index} has no string ${key}`)
      }
      return row[key] as string
    }
    const numberAt = (key: string): number => {
      if (typeof row[key] !== "number" || !Number.isFinite(row[key])) {
        throw new Error(`campaign row ${index} has no finite number ${key}`)
      }
      return row[key] as number
    }
    const booleanAt = (key: string): boolean => {
      if (typeof row[key] !== "boolean") {
        throw new Error(`campaign row ${index} has no boolean ${key}`)
      }
      return row[key] as boolean
    }
    return {
      passed: booleanAt("passed"),
      passes: numberAt("passes"),
      proportion: numberAt("proportion"),
      proportionMin: numberAt("proportion_min"),
      proportionPassed: booleanAt("proportion_passed"),
      cpLow: numberAt("cp_low"),
      cpHigh: numberAt("cp_high"),
      streams: numberAt("streams"),
      test: stringAt("test"),
      uniformityChiSquare: numberAt("uniformity_chi_square"),
      uniformityP: numberAt("uniformity_p"),
      uniformityPassed: booleanAt("uniformity_passed"),
    }
  })
}
