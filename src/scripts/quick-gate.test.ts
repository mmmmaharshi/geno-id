/// <reference types="node" />

import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import path from "node:path"
import { test } from "node:test"

import { shouldRunHeavy } from "./quick-gate.ts"

const root = path.resolve(import.meta.dirname, "..", "..")

const bridge = path.join(root, "src", "scripts", "nist-bridge.py")

void test("gate clean without weekly flag skips the heavy battery", () => {
  assert.equal(shouldRunHeavy({ gateClean: true, weekly: false }), false)
})

void test("gate failure runs the heavy battery", () => {
  assert.equal(shouldRunHeavy({ gateClean: false, weekly: false }), true)
})

void test("weekly flag runs the heavy battery even when the gate is clean", () => {
  assert.equal(shouldRunHeavy({ gateClean: true, weekly: true }), true)
})

void test("shouldRunHeavy matches the nist-bridge.py gate_decision twin", () => {
  const combos: Array<[boolean, boolean]> = [
    [true, false],
    [false, false],
    [true, true],
    [false, true],
  ]

  const calls = combos
    .map(
      ([clean, weekly]) =>
        "nb.gate_decision(" +
        (clean ? "True" : "False") +
        ", " +
        (weekly ? "True" : "False") +
        ")"
    )
    .join(", ")

  const expr =
    "import importlib.util; spec = importlib.util.spec_from_file_location(" +
    String.fromCharCode(34) +
    "nb" +
    String.fromCharCode(34) +
    ", " +
    JSON.stringify(bridge) +
    "); nb = importlib.util.module_from_spec(spec); spec.loader.exec_module(nb); print(" +
    calls +
    ")"

  const out = execFileSync("python", ["-c", expr], {
    encoding: "utf8",
    timeout: 120_000,
  })

  const twin = out.trim().split(" ")

  assert.deepEqual(
    combos.map(([clean, weekly]) =>
      shouldRunHeavy({ gateClean: clean, weekly })
    ),
    twin.map((v) => v === "True")
  )
})
