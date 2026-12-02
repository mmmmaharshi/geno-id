/// <reference types="node" />

import assert from "node:assert/strict"
import { createHash } from "node:crypto"
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { test } from "node:test"

import { verifyEvidenceTree } from "./verify-evidence-core.ts"

const fixture = (): {
  dir: string
  write: (rel: string, body: string) => void
} => {
  const dir = mkdtempSync(path.join(tmpdir(), "evidence-"))

  return {
    dir,

    write(rel, body) {
      const abs = path.join(dir, rel)

      mkdirSync(path.dirname(abs), { recursive: true })

      writeFileSync(abs, body, "utf8")
    },
  }
}

const nullValue: null = JSON.parse("null") as null

void test("every mapped artifact present verifies", () => {
  const f = fixture()

  try {
    f.write("results/a.json", "{}")

    const result = verifyEvidenceTree(
      {
        artifacts: {
          one: { artifact: "results/a.json" },
        },

        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(result.missing.length, 0)

    assert.equal(result.checked, 1)
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a missing mapped artifact is reported", () => {
  const f = fixture()

  try {
    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/gone.json" } },
        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(result.missing.length, 1)

    assert.equal(result.missing[0].id, "one")

    assert.equal(result.missing[0].spec, "results/gone.json")
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a comma-separated list of artifacts is checked element by element", () => {
  const f = fixture()

  try {
    f.write("results/a.json", "{}")

    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/a.json, results/gone.json" } },

        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(result.checked, 2)

    assert.equal(result.missing.length, 1)
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a glob resolves to the files that match it", () => {
  const f = fixture()

  try {
    f.write("golden/one.txt", "a")

    f.write("golden/two.txt", "b")

    f.write("golden/other.md", "c")

    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "golden/*.txt" } },
        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(result.missing.length, 0)

    assert.equal(result.checked, 1)
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a glob that matches nothing is missing", () => {
  const f = fixture()

  try {
    f.write("golden/one.md", "a")

    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "golden/*.txt" } },
        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(result.missing.length, 1)
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a metric expectation that matches the artifact verifies", () => {
  const f = fixture()

  try {
    f.write("results/a.json", JSON.stringify({ derived: { ratio: 9.55 } }))

    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/a.json" } },

        metrics: [
          { artifact: "results/a.json", path: "derived.ratio", value: 9.55 },
        ],

        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(result.metricMismatches.length, 0)
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a metric expectation that drifted from the artifact is reported", () => {
  const f = fixture()

  try {
    f.write("results/a.json", JSON.stringify({ derived: { ratio: 9.55 } }))

    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/a.json" } },

        metrics: [
          { artifact: "results/a.json", path: "derived.ratio", value: 5.53 },
        ],

        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(result.metricMismatches.length, 1)

    assert.equal(result.metricMismatches[0].expectation.value, 5.53)

    assert.equal(result.metricMismatches[0].actual, 9.55)
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a metric expectation with a missing JSON path is reported", () => {
  const f = fixture()

  try {
    f.write("results/a.json", JSON.stringify({ derived: {} }))

    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/a.json" } },

        metrics: [
          { artifact: "results/a.json", path: "derived.ratio", value: 9.55 },
        ],

        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(result.metricMismatches.length, 1)

    assert.equal(result.metricMismatches[0].actual, nullValue)
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a version mismatch between the manifest and the package is an error", () => {
  const f = fixture()

  try {
    f.write("results/a.json", "{}")

    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/a.json" } },
        packageVersionFromPackage: "1.2.4",
        package_version: "1.2.3",
      },

      f.dir
    )

    assert.equal(
      result.versionError,
      "manifest package_version 1.2.3 != package.json 1.2.4"
    )
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a pinned sha256 verifies content and reports tampering", () => {
  const f = fixture()

  try {
    f.write("results/a.json", "{}")

    const good = createHash("sha256").update("{}").digest("hex")

    const ok = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/a.json", sha256: good } },
        package_version: "1.2.3",
      },
      f.dir
    )

    assert.equal(ok.missing.length, 0)

    assert.equal(ok.hashMismatches.length, 0)

    const tampered = verifyEvidenceTree(
      {
        artifacts: {
          one: { artifact: "results/a.json", sha256: "0".repeat(64) },
        },
        package_version: "1.2.3",
      },
      f.dir
    )

    assert.equal(tampered.hashMismatches.length, 1)

    assert.equal(tampered.hashMismatches[0].id, "one")

    assert.equal(tampered.hashMismatches[0].expected, "0".repeat(64))

    const unpinned = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/a.json" } },
        package_version: "1.2.3",
      },
      f.dir
    )

    assert.equal(unpinned.missing.length, 0)
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})

void test("a version mismatch inside the release identity is an error", () => {
  const f = fixture()

  try {
    f.write("results/a.json", "{}")

    const result = verifyEvidenceTree(
      {
        artifacts: { one: { artifact: "results/a.json" } },

        package_version: "1.2.3",

        releaseIdentityVersion: "1.0.0",
      },

      f.dir
    )

    assert.match(
      result.versionError ?? "",
      /release identity 1\.0\.0 != package\.json 1\.2\.3/u
    )
  } finally {
    rmSync(f.dir, { force: true, recursive: true })
  }
})
