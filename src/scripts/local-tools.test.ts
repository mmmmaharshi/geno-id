/// <reference types="node" />

import assert from "node:assert/strict"
import { test } from "node:test"

import {
  PINNED_VERSIONS,
  dieharderInvocation,
  parseDieharderVersion,
  practrandInvocation,
  probeCommandText,
  probeToolAvailable,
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

void test("pinned versions record the verified local builds", () => {
  assert.equal(PINNED_VERSIONS.dieharder, "3.31.1")
  assert.equal(PINNED_VERSIONS.practrand, "0.96")
  assert.equal(PINNED_VERSIONS.testu01, "1.2.3")
})
