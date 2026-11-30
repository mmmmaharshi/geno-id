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
