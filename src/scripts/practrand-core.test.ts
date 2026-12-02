/// <reference types="node" />

import assert from "node:assert/strict"
import { test } from "node:test"

import {
  countVerdicts,
  failedPractrandNames,
  parsePractrandOutput,
} from "./practrand-core.ts"

void test("parsePractrandOutput reads the name, p-value, and evaluation from a result row", () => {
  const rows = parsePractrandOutput(
    "BCFN(2+0,13-7U)                   R=  +2.4  p = 0.149     normal"
  )

  assert.equal(rows.length, 1)

  assert.equal(rows[0].name, "BCFN(2+0,13-7U)")

  assert.equal(rows[0].p, 0.149)

  assert.equal(rows[0].verdict, "normal")
})

void test("parsePractrandOutput reads approximate p-values", () => {
  const rows = parsePractrandOutput(
    "Gap-16:C                          R=  -0.6  p~= 0.331     normal"
  )

  assert.equal(rows.length, 1)

  assert.equal(rows[0].p, 0.331)
})

void test("parsePractrandOutput ignores header and summary lines", () => {
  const rows = parsePractrandOutput(
    [
      "RNG_test using PractRand version 0.96",
      "  Test Name                         Raw       Processed     Evaluation",
      "  BCFN(2+0,13-7U)                   R=  +2.4  p = 0.149     normal",
      "  no anomalies in 138 test result(s)",
    ].join("\n")
  )

  assert.equal(rows.length, 1)

  assert.equal(rows[0].name, "BCFN(2+0,13-7U)")
})

void test("parsePractrandOutput rejects a p-value outside the unit interval", () => {
  const rows = parsePractrandOutput("bad test   R=  +9.9  p = 1.5     FAIL")

  assert.equal(rows.length, 0)
})

void test("parsePractrandOutput reads scientific-notation p-values", () => {
  const rows = parsePractrandOutput(
    "rare test   R=  +5.0  p = 1.2e-05   unusual"
  )

  assert.equal(rows.length, 1)

  assert.equal(rows[0].p, 1.2e-5)

  assert.equal(rows[0].verdict, "unusual")
})

void test("countVerdicts separates passes, failures, and unassessed rows", () => {
  const rows = parsePractrandOutput(
    [
      "ok test     R=  +0.1  p = 0.5       normal",
      "odd test    R=  +4.0  p = 0.001     unusual",
      "mystery     R=  +1.0  p = 0.4       inconclusive",
    ].join("\n")
  )

  const counts = countVerdicts(rows)

  assert.equal(counts.passed, 1)

  assert.equal(counts.failed, 1)

  assert.equal(counts.unassessed, 1)
})

void test("parsePractrandOutput returns no rows for output that carries no results", () => {
  assert.deepEqual(parsePractrandOutput("practrand: command not found"), [])

  assert.deepEqual(parsePractrandOutput(""), [])
})

void test("failedPractrandNames lists every unusual test by name", () => {
  const rows = parsePractrandOutput(
    [
      "ok test     R=  +0.1  p = 0.5       normal",
      "odd test    R=  +4.0  p = 0.001     unusual",
    ].join("\n")
  )

  assert.deepEqual(failedPractrandNames(rows), ["odd test"])
})
