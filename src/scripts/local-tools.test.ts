/// <reference types="node" />

import assert from "node:assert/strict"
import { test } from "node:test"

import { shouldRunHeavy } from "./quick-gate.ts"

import {
  PINNED_VERSIONS,
  PRACTRAND_TARGET_BITS,
  TESTU01_SUITE_ORDER,
  dieharderFullInvocation,
  dieharderInvocation,
  nextPractrandTlmax,
  parseDieharderVersion,
  parseHeavyGate,
  practrandInvocation,
  practrandTlmaxExp,
  probeCommandText,
  probeToolAvailable,
  resolvePractRandWslTool,
  testu01Invocation,
} from "./local-tools.ts"

void test("parseDieharderVersion reads 3.31.1 from -V output", () => {
  assert.equal(parseDieharderVersion("3.31.1\n"), "3.31.1")
})

void test("dieharderInvocation prefers the native binary and falls back to WSL", () => {
  assert.deepEqual(dieharderInvocation(true), {
    args: ["-V"],
    cmd: "dieharder",
  })

  assert.deepEqual(dieharderInvocation(false), {
    args: ["dieharder", "-V"],
    cmd: "wsl",
  })
})

void test("practrandInvocation pipes the sample over stdin to RNG_test", () => {
  const native = practrandInvocation(true, "RNG_test", ["-tl", "32"])

  assert.equal(native.cmd, "RNG_test")
  assert.ok(!native.args.includes("sample.bin"))
  assert.equal(native.stdin, "pipe")

  const viaWsl = practrandInvocation(false, "RNG_test", ["-tl", "32"])

  assert.equal(viaWsl.cmd, "wsl")
  assert.ok(viaWsl.args.includes("RNG_test"))
  assert.equal(viaWsl.stdin, "pipe")
})

void test("probeToolAvailable answers true for a present tool and false for a missing one", () => {
  assert.equal(probeToolAvailable("node", ["--version"]), true)
  assert.equal(probeToolAvailable("genoid-no-such-tool", ["-V"]), false)
})

void test("probeCommandText returns stdout for a present tool and null for a missing one", () => {
  const out = probeCommandText("node", ["--version"])
  assert.match(out ?? "", /v\d+\.\d+/u)
  assert.equal(probeCommandText("genoid-no-such-tool", ["-V"]), null)
})

void test("testu01Invocation stages SmallCrush then Crush then BigCrush through the Linux layer", () => {
  assert.deepEqual(TESTU01_SUITE_ORDER, ["smallcrush", "crush", "bigcrush"])

  const native = testu01Invocation(true, "smallcrush", "sample.bin")

  assert.equal(native.cmd, "smallcrush")
  assert.deepEqual(native.args, ["sample.bin"])
  assert.equal(native.stdin, "pipe")

  const viaWsl = testu01Invocation(false, "bigcrush", "sample.bin")

  assert.equal(viaWsl.cmd, "wsl")
  assert.ok(viaWsl.args.includes("bigcrush"))
})

void test("dieharderFullInvocation runs the full battery for the no-compromise end-state", () => {
  const full = dieharderFullInvocation(true)

  assert.equal(full.cmd, "dieharder")
  assert.ok(full.args.includes("-a"))
})

void test("nextPractrandTlmax resumes toward the 32G-bit target", () => {
  assert.equal(PRACTRAND_TARGET_BITS, 34_359_738_368)
  assert.equal(nextPractrandTlmax([], PRACTRAND_TARGET_BITS), 100_000_000)
  assert.equal(
    nextPractrandTlmax([100_000_000], PRACTRAND_TARGET_BITS),
    PRACTRAND_TARGET_BITS
  )
  assert.equal(
    nextPractrandTlmax(
      [100_000_000, PRACTRAND_TARGET_BITS],
      PRACTRAND_TARGET_BITS
    ),
    null
  )
})

void test("resolvePractRandWslTool prefers PATH and falls back to the persistent WSL build", () => {
  assert.equal(
    resolvePractRandWslTool(() => true),
    "RNG_test"
  )
  assert.equal(
    resolvePractRandWslTool((args) => args[0] !== "RNG_test"),
    "~/genoid-suites/RNG_test"
  )
  assert.equal(
    resolvePractRandWslTool(() => false),
    null
  )
})

void test("practrandTlmaxExp emits the log2-byte target capped at the sample file size", () => {
  assert.equal(practrandTlmaxExp(100_000_000, 12_500_013), 23)
  assert.equal(practrandTlmaxExp(34_359_738_368, 12_500_013), 23)
  assert.equal(practrandTlmaxExp(34_359_738_368, 4_294_967_296), 32)
})

void test("pinned versions record the verified local builds", () => {
  assert.equal(PINNED_VERSIONS.dieharder, "3.31.1")
  assert.equal(PINNED_VERSIONS.practrand, "0.96")
  assert.equal(PINNED_VERSIONS.testu01, "1.2.3")
})

void test("parseHeavyGate defaults to a clean gate with no weekly demand", () => {

  assert.deepEqual(parseHeavyGate([]), { gateClean: true, weekly: false })

})

void test("parseHeavyGate reads --weekly and --gate-fail", () => {

  assert.deepEqual(parseHeavyGate(["--weekly"]), {

    gateClean: true,

    weekly: true,

  })

  assert.deepEqual(parseHeavyGate(["--gate-fail"]), {

    gateClean: false,

    weekly: false,

  })

})

void test("heavy runners skip unless the gate fails or weekly demand exists", () => {

  assert.equal(shouldRunHeavy(parseHeavyGate([])), false)

  assert.equal(shouldRunHeavy(parseHeavyGate(["--gate-fail"])), true)

  assert.equal(shouldRunHeavy(parseHeavyGate(["--weekly"])), true)

  assert.equal(

    shouldRunHeavy(parseHeavyGate(["--weekly", "--gate-fail"])),

    true

  )

})
