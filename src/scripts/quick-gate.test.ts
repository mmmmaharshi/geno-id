/// <reference types="node" />

import assert from "node:assert/strict"
import { test } from "node:test"

import { shouldRunHeavy } from "./quick-gate.ts"

void test("gate clean without weekly flag skips the heavy battery", () => {
  assert.equal(shouldRunHeavy({ gateClean: true, weekly: false }), false)
})

void test("gate failure runs the heavy battery", () => {
  assert.equal(shouldRunHeavy({ gateClean: false, weekly: false }), true)
})

void test("weekly flag runs the heavy battery even when the gate is clean", () => {
  assert.equal(shouldRunHeavy({ gateClean: true, weekly: true }), true)
})
