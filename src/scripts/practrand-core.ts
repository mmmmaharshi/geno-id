import { nullValue } from "./shared/runtime-values.ts"

// Output parsing for the PractRand battery (`RNG_test stdin -a` table).

//

// Each result row carries the test name, the raw sigma, one p-value, and

// PractRand's own evaluation word:

//

//   BCFN(2+0,13-7U)    R=  +2.4  p = 0.149     normal

//   Gap-16:C           R=  -0.6  p~= 0.331     normal

//

// The parser is deliberately tolerant of the surrounding layout and strict

// About the numbers: a row is only accepted when a p-value in [0, 1] is

// Found, so a line that does not carry a p-value cannot be counted as a

// Pass. A run whose output yields no rows at all is a failure, not an

// Empty pass.

export interface PractRandRow {
  name: string

  /** P-value as reported before assessment. */

  p: number

  /** P-value after PractRand's own assessment. */

  assessedP: number

  /** PractRand's verdict, when the line carries one. */

  verdict: string | null
}

const ROW_RE =
  /^\s*(?<name>.+?)\s+R=\s*[+-]?\d+(?:\.\d+)?\s+p\s*~?=\s*(?<p>\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\s+(?<eval>[A-Za-z][A-Za-z !]*?)\s*$/u

export const parsePractrandOutput = (output: string): PractRandRow[] => {
  const rows: PractRandRow[] = []

  for (const line of output.split("\n")) {
    const match = ROW_RE.exec(line)

    if (match?.groups) {
      const p = Number(match.groups.p)

      if (Number.isFinite(p) && p >= 0 && p <= 1) {
        rows.push({
          assessedP: p,

          name: match.groups.name.trim(),

          p,

          verdict: match.groups.eval.trim(),
        })
      }
    }
  }

  return rows
}

/**
 * A row is a failure when PractRand reports an unusual result. A row with
 * no verdict is not a pass either: it is counted as unassessed, so a run
 * that produced unparseable output cannot be reported as clean.
 *
 * @param {readonly PractRandRow[]} rows Parsed PractRand rows.
 * @returns {{ passed: number; failed: number; unassessed: number }} Counts of passed, failed, and unassessed rows.
 */

const FAIL_RE = /unusual|suspicious|fail/iu

const PASS_RE = /\bnormal\b|\bpass\b/iu

export const failedPractrandNames = (rows: readonly PractRandRow[]): string[] =>
  rows
    .filter((row) => row.verdict !== nullValue && FAIL_RE.test(row.verdict))
    .map((row) => row.name)

export const countVerdicts = (
  rows: readonly PractRandRow[]
): {
  passed: number

  failed: number

  unassessed: number
} => {
  let passed = 0

  let failed = 0

  let unassessed = 0

  for (const row of rows) {
    if (row.verdict === nullValue) {
      unassessed += 1
    } else if (FAIL_RE.test(row.verdict)) {
      failed += 1
    } else if (PASS_RE.test(row.verdict)) {
      passed += 1
    } else {
      unassessed += 1
    }
  }

  return { failed, passed, unassessed }
}
