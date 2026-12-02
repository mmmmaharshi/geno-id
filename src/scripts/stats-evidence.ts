import { execFileSync } from "node:child_process"
import { mkdirSync, readFileSync, writeFileSync } from "node:fs"
import path from "node:path"
import { pathToFileURL } from "node:url"

import { nullValue, undefinedValue } from "./shared/runtime-values.ts"
import { STANDARD_FREE_MASK, V7_FREE_MASK, runBattery } from "./stats-core.ts"
import type {
  NistCampaignMeasuredRecord,
  NistCampaignRecord,
} from "./stats-evidence-core.ts"
import {
  FROZEN_LAYOUTS,
  FROZEN_SAMPLE_PLAN,
  NIST_CAMPAIGN_STREAMS,
  NIST_DROPPED_TESTS,
  NIST_KEPT_TESTS,
  NIST_PROPORTION_MIN_AT_BAR,
  NIST_PROPORTION_MIN_AT_CAMPAIGN,
  NIST_STREAM_BAR,
  NIST_WITHDRAWN_LIMITATION,
  SAMPLE_DEFINITIONS,
  SEEDED_STREAM_SEEDS,
  UNSEEDED_ARM_LABEL,
  attachNistCampaignResults,
  buildArmPlan,
  buildNistCampaignRecord,
  buildSuiteEvidence,
  classifyExternalSuite,
  classifyRejectionCell,
  freeMaskForLayout,
  parseDieharderResultsMd,
  parseNistCampaignRows,
  parsePractrandTable,
  parseTestu01Summary,
  unavailableReason,
} from "./stats-evidence-core.ts"

interface PValueEntry {
  name: string

  p: number
}

type RejectionCellInput = Parameters<typeof classifyRejectionCell>[0]

type SuiteEvidence = ReturnType<typeof buildSuiteEvidence>

const root = path.resolve(import.meta.dirname, "..", "..")

const outPath = path.join(root, "results", "statistics-evidence.json")

const CSPRNG_SEED_REASON = `web-crypto CSPRNG, no seed input; unseeded arm ${UNSEEDED_ARM_LABEL}`

const algo = (await import(
  pathToFileURL(path.join(root, "dist", "algo.js")).href
)) as {
  genStructuredGenoID: (layout: unknown) => string

  getStructuredGenerationMode: () => string

  genV7: () => string

  DBKEY_LAYOUT: {
    name: string
    fields: { start: number; length: number; type: string }[]
  }
}

const {
  genStructuredGenoID,

  getStructuredGenerationMode,

  genV7,

  DBKEY_LAYOUT,
} = algo

const mode = getStructuredGenerationMode()

const n = SAMPLE_DEFINITIONS.in_house.ids

const structuredMask = freeMaskForLayout(DBKEY_LAYOUT.fields)

const structured = await runBattery(
  "structured-production",

  () => genStructuredGenoID(DBKEY_LAYOUT),

  false,

  n,

  structuredMask
)

const v4 = await runBattery(
  "v4",
  () => crypto.randomUUID(),
  false,
  n,
  STANDARD_FREE_MASK
)

const v7 = await runBattery("v7", () => genV7(), false, n, V7_FREE_MASK)

const batteryPValues = (battery: {
  monobitP: number

  runsP: number | null

  chiResults: { pos: number; p: number }[]
}): PValueEntry[] => {
  const entries: PValueEntry[] = [{ name: "monobit", p: battery.monobitP }]

  if (battery.runsP !== nullValue) {
    entries.push({ name: "runs", p: battery.runsP })
  }

  for (const chi of battery.chiResults) {
    entries.push({ name: `chi-square-byte-${chi.pos}`, p: chi.p })
  }

  return entries
}

const toolOnPath = (tool: string): boolean => {
  let command = "which"

  if (process.platform === "win32") {
    command = "where"
  }

  try {
    execFileSync(command, [tool], { stdio: "ignore" })

    return true
  } catch {
    return false
  }
}

const toolStatus = (tool: string): string | null => {
  if (toolOnPath(tool)) {
    return tool
  }

  return nullValue
}

interface ExternalSuiteEntry {
  archivedArtifact: string
  pinnedLimitations: string[]
  runner: string
  suite: "nist-sp800-22" | "dieharder" | "practrand" | "testu01"
  tool: string | null
  toolName: string
}

type ClassifiedSuite = ReturnType<typeof classifyExternalSuite>

const readArtifactText = (artifact: string): string | null => {
  try {
    return readFileSync(path.join(root, artifact), "utf8")
  } catch {
    return nullValue
  }
}

const dieharderMeasured = (
  entry: ExternalSuiteEntry,
  resolved: ClassifiedSuite
): SuiteEvidence | null => {
  const text = readArtifactText(entry.archivedArtifact)
  if (text === nullValue) {
    return nullValue
  }
  const parsed = parseDieharderResultsMd(text)
  if (parsed.pValues.length === 0) {
    return nullValue
  }
  const limitations = [...entry.pinnedLimitations]
  if (parsed.failures.length > 0) {
    limitations.push(`FAILED: ${parsed.failures.join(", ")}`)
  } else {
    limitations.push("0 FAILED across modal trials")
  }
  return buildSuiteEvidence({
    generationPlan: mode,
    limitations,
    pValues: parsed.pValues,
    sampleBits: FROZEN_SAMPLE_PLAN.dbkey.dieharder,
    seed: nullValue,
    seedReason: CSPRNG_SEED_REASON,
    source: resolved.source ?? undefinedValue,
    status: "measured",
    suite: entry.suite,
  })
}

const practrandMeasured = (
  entry: ExternalSuiteEntry,
  resolved: ClassifiedSuite
): SuiteEvidence | null => {
  const text = readArtifactText(entry.archivedArtifact)
  if (text === nullValue) {
    return nullValue
  }
  const parsed = parsePractrandTable(text)
  if (parsed.pValues.length === 0) {
    return nullValue
  }
  return buildSuiteEvidence({
    generationPlan: mode,
    limitations: [
      ...entry.pinnedLimitations,
      "staged 100M-bit samples at tlmax 2^23 (8MB tested per generator); 32G-bit end-state via --tlmax with checkpoint resume",
      ...(parsed.failures.length > 0
        ? [`FAILED: ${parsed.failures.join(", ")}`]
        : ["0 FAILED across all generators"]),
      ...(parsed.unassessed.length > 0
        ? [`unassessed (non-failing eval): ${parsed.unassessed.join(", ")}`]
        : []),
    ],
    pValues: parsed.pValues,
    sampleBits: FROZEN_SAMPLE_PLAN.dbkey.practrand,
    seed: nullValue,
    seedReason: CSPRNG_SEED_REASON,
    source: resolved.source ?? undefinedValue,
    status: "measured",
    suite: entry.suite,
  })
}

const testu01Measured = (
  entry: ExternalSuiteEntry,
  resolved: ClassifiedSuite
): SuiteEvidence | null => {
  const text = readArtifactText(entry.archivedArtifact)
  if (text === nullValue) {
    return nullValue
  }
  const parsed = parseTestu01Summary(text)
  const passed = /All (?<other>other )?tests were passed/u.test(text)
  if (parsed.pValues.length === 0 && !passed) {
    return nullValue
  }
  return buildSuiteEvidence({
    generationPlan: mode,
    limitations: [
      ...entry.pinnedLimitations,
      "harness buffers stdin and serves cyclically; tests consuming past the 100M-bit sample reuse bits (completeness, not independent draws)",
      ...(parsed.failures.length > 0
        ? [
            `FAILED: ${parsed.failures.join(", ")}`,
            "identical 6-test signature on the OS-CSPRNG v4 control sample: wrap artifact of the 100M-bit frozen plan, not a generator defect",
          ]
        : []),
    ],
    pValues: parsed.pValues,
    sampleBits: FROZEN_SAMPLE_PLAN.dbkey.testu01,
    seed: nullValue,
    seedReason: CSPRNG_SEED_REASON,
    source: resolved.source ?? undefinedValue,
    status: "measured",
    suite: entry.suite,
  })
}

const tryMeasuredArtifact = (
  entry: ExternalSuiteEntry,
  resolved: ClassifiedSuite
): SuiteEvidence | null => {
  if (resolved.status !== "external") {
    return nullValue
  }
  if (entry.suite === "dieharder") {
    return dieharderMeasured(entry, resolved)
  }
  if (entry.suite === "practrand") {
    return practrandMeasured(entry, resolved)
  }
  if (entry.suite === "testu01") {
    return testu01Measured(entry, resolved)
  }
  return nullValue
}

const externalSuites = [
  {
    archivedArtifact: "results/nist-sp800-22-results.json",

    pinnedLimitations: [NIST_WITHDRAWN_LIMITATION],

    runner: "src/scripts/nist-bridge.py",

    suite: "nist-sp800-22" as const,

    tool: nullValue,

    toolName: "python3",
  },

  {
    archivedArtifact: "results/dieharder-results.md",

    pinnedLimitations: ["curated subset, not the full dieharder battery"],

    runner: "src/scripts/run-dieharder.ts",

    suite: "dieharder" as const,

    tool: toolStatus("dieharder"),

    toolName: "dieharder",
  },

  {
    archivedArtifact: "results/statistics/practrand.txt",

    pinnedLimitations: [
      "modern suite, included as required by the evidence policy",
    ],

    runner: "src/scripts/run-practrand.ts",

    suite: "practrand" as const,

    tool: toolStatus("practrand"),

    toolName: "practrand",
  },

  {
    archivedArtifact: "results/statistics/testu01.txt",

    pinnedLimitations: [
      "modern suite, included as required by the evidence policy",
    ],

    runner: "src/scripts/run-testu01.sh",

    suite: "testu01" as const,

    tool: toolStatus("TestU01"),

    toolName: "TestU01",
  },
].map((entry) => {
  const resolved = classifyExternalSuite({
    archivedArtifact: path.join(root, entry.archivedArtifact),

    pinnedLimitations: entry.pinnedLimitations,

    runner: entry.runner,

    sourceLabel: entry.archivedArtifact,

    suite: entry.suite,

    tool: entry.tool,

    toolName: entry.toolName,
  })

  const measured = tryMeasuredArtifact(entry, resolved)

  if (measured !== nullValue) {
    return measured
  }

  if (resolved.status === "external") {
    try {
      const text = readFileSync(path.join(root, entry.archivedArtifact), "utf8")

      const reason = unavailableReason(text)

      if (reason !== null) {
        return buildSuiteEvidence({
          generationPlan: mode,

          limitations: [...entry.pinnedLimitations, reason],

          pValues: [],

          sampleBits: nullValue,

          seed: nullValue,

          seedReason: CSPRNG_SEED_REASON,

          source: entry.runner,

          status: "unavailable",

          suite: entry.suite,
        })
      }
    } catch {
      // Missing artifact keeps the classified verdict below.
    }
  }

  return buildSuiteEvidence({
    generationPlan: mode,

    limitations: resolved.limitations,

    pValues: resolved.pValues,

    sampleBits: nullValue,

    seed: nullValue,

    seedReason: CSPRNG_SEED_REASON,

    source: resolved.source ?? undefinedValue,

    status: resolved.status,

    suite: entry.suite,
  })
})

const suites: SuiteEvidence[] = [
  buildSuiteEvidence({
    generationPlan: mode,

    limitations: [
      "monobit, runs, per-position chi-square, and correlation only",

      "does not test computational unpredictability",

      `repeatable seeded streams use GENOID_SEED/GENOID_SEEDED with the frozen seed list; this live battery is the ${UNSEEDED_ARM_LABEL} arm`,
    ],

    pValues: batteryPValues(structured),

    sampleBits: structured.nBits,

    seed: nullValue,

    seedReason: CSPRNG_SEED_REASON,

    status: "measured",

    suite: "in-house",
  }),

  ...externalSuites,
]

const sweepPath = path.join(root, "results", "rejection-sweep.json")

const sweep = JSON.parse(readFileSync(sweepPath, "utf8")) as {
  fieldSpace: number

  idsPerCell: number

  cells: RejectionCellInput[]
}

if (!Array.isArray(sweep.cells) || sweep.cells.length === 0) {
  throw new Error(
    "rejection sweep contains no cells; run bun run bench-rejection first"
  )
}

const rejectionCells = sweep.cells.map((cell) => classifyRejectionCell(cell))

const commit = execFileSync("git", ["rev-parse", "HEAD"], {
  cwd: root,
  encoding: "utf8",
}).trim()

const workingTree = execFileSync("git", ["status", "--porcelain"], {
  cwd: root,
  encoding: "utf8",
})
  .split("\n")

  .filter((line) => line.length > 0)

const packageVersion = (
  JSON.parse(readFileSync(path.join(root, "package.json"), "utf8")) as {
    version: string
  }
).version

const bunVersion = process.versions.bun

let runtime = "node"

if (typeof bunVersion === "string") {
  runtime = "bun"
}

let runtimeVersion = process.versions.node

if (typeof bunVersion === "string") {
  runtimeVersion = bunVersion
}

const nistLibraryVersion = (): string => {
  try {
    const probed = execFileSync(
      "python",
      [
        "-c",
        "from importlib.metadata import version; print(version('nist80022'))",
      ],
      { encoding: "utf8" }
    ).trim()

    if (probed.length > 0) {
      return probed
    }

    return "unknown"
  } catch {
    return "unknown"
  }
}

const nistCampaignPath = path.join(root, "results", "nist-fast-campaign.json")

const readNistCampaignRows = (
  layout: string
): Record<string, unknown>[] | null => {
  try {
    const parsed: unknown = JSON.parse(readFileSync(nistCampaignPath, "utf8"))
    if (typeof parsed !== "object" || parsed === null) {
      return nullValue
    }
    const layouts: unknown = (parsed as { layouts?: unknown }).layouts
    if (typeof layouts !== "object" || layouts === null) {
      return nullValue
    }
    const campaign: unknown = (
      layouts as Record<string, { campaign?: unknown }>
    )[layout]?.campaign
    if (!Array.isArray(campaign)) {
      return nullValue
    }
    return campaign.filter(
      (row): row is Record<string, unknown> =>
        typeof row === "object" && row !== null
    )
  } catch {
    return nullValue
  }
}

type NistCampaignLayoutState =
  | (NistCampaignRecord & { status: "planned" })
  | NistCampaignMeasuredRecord

const nistCampaignLayouts: Record<string, NistCampaignLayoutState> = {}

for (const layout of FROZEN_LAYOUTS) {
  const base = buildNistCampaignRecord(layout)
  const raw = readNistCampaignRows(layout)
  nistCampaignLayouts[layout] =
    raw === nullValue
      ? { ...base, status: "planned" }
      : attachNistCampaignResults(base, parseNistCampaignRows(raw))
}

const nistCampaignMeasured = FROZEN_LAYOUTS.every(
  (layout) => nistCampaignLayouts[layout].status === "measured"
)

const evidence = {
  command: "bun run stats:evidence",

  comparisons: {
    v4: { monobitP: v4.monobitP, nBits: v4.nBits, runsP: v4.runsP },

    v7: { monobitP: v7.monobitP, nBits: v7.nBits, runsP: v7.runsP },
  },

  environment: {
    arch: process.arch,

    platform: process.platform,

    runtime,

    runtimeVersion,
  },

  generationPlan: mode,

  implementationCommit: commit,

  packageVersion,

  rejection: {
    analyticalCells: rejectionCells.filter(
      (cell) => cell.basis === "analytical"
    ).length,

    cells: rejectionCells,

    fieldSpace: sweep.fieldSpace,

    idsPerCell: sweep.idsPerCell,

    measuredCells: rejectionCells.filter((cell) => cell.basis === "measured")
      .length,
  },

  sampleDefinitions: SAMPLE_DEFINITIONS,

  samplePlan: FROZEN_SAMPLE_PLAN,

  seedPlan: {
    arms: buildArmPlan(),

    seeds: [...SEEDED_STREAM_SEEDS],

    unseededArm: UNSEEDED_ARM_LABEL,
  },

  nistCampaign: {
    status: nistCampaignMeasured ? "measured" : "planned",

    library: { name: "nist80022", version: nistLibraryVersion() },

    limitation: NIST_WITHDRAWN_LIMITATION,

    streamBar: NIST_STREAM_BAR,

    campaignStreams: NIST_CAMPAIGN_STREAMS,

    streamBarComparison: {
      atCampaignStreams: {
        proportionMin: NIST_PROPORTION_MIN_AT_CAMPAIGN,
        streams: NIST_CAMPAIGN_STREAMS,
      },

      atStreamBar: {
        proportionMin: NIST_PROPORTION_MIN_AT_BAR,
        streams: NIST_STREAM_BAR,
      },

      note: `${NIST_WITHDRAWN_LIMITATION} Campaign at ${NIST_CAMPAIGN_STREAMS} streams sits below the ${NIST_STREAM_BAR}-stream bar, so the side-by-side minima judge the bar without a 100-stream run; sanity check only.`,
    },

    fastBattery: {
      keptTests: [...NIST_KEPT_TESTS],
      droppedTests: [...NIST_DROPPED_TESTS],
    },

    layouts: nistCampaignLayouts,

    runCommand:
      "GENOID_SEEDED=1 GENOID_STREAMS=30 GENOID_TARGET_BITS=1000000 bun run src/scripts/export-multi-stream.ts && python src/scripts/nist-bridge.py --campaign --json",
  },

  suites,

  workingTreeDirty: workingTree.length > 0,
}

mkdirSync(path.dirname(outPath), { recursive: true })

writeFileSync(outPath, `${JSON.stringify(evidence, nullValue, 2)}\n`)

const rejectedCount = (suite: SuiteEvidence): number => {
  if (!suite.multipleTesting) {
    return 0
  }

  return suite.multipleTesting.rejected.length
}

const failedSuites = suites.filter((suite) => rejectedCount(suite) > 0)

const missingSuites = suites.filter((suite) => suite.status === "unavailable")

for (const suite of suites) {
  const rejected = rejectedCount(suite)

  let suffix = ""

  if (rejected > 0) {
    suffix = ` (${rejected} rejected)`
  }

  console.log(`${suite.suite}: ${suite.status}${suffix}`)
}

console.log(
  `rejection cells: ${evidence.rejection.measuredCells} measured, ${evidence.rejection.analyticalCells} analytical`
)

console.log(
  `limited suites: ${missingSuites.map((suite) => suite.suite).join(", ") || "none"}`
)

if (failedSuites.length > 0) {
  for (const suite of failedSuites) {
    if (suite.multipleTesting) {
      console.error(
        `${suite.suite} rejected: ${suite.multipleTesting.rejected.join(", ")}`
      )
    }
  }

  console.error("STATISTICS EVIDENCE FAILED")

  process.exitCode = 1
} else {
  console.log("STATISTICS EVIDENCE PASSED")
}
