const path = require("path");
const fs = require("node:fs");
const { execSync } = require("node:child_process");

const TRIPLES = {
  win32: { x64: "win32-x64-msvc", arm64: "win32-arm64-msvc" },
  darwin: { x64: "darwin-x64", arm64: "darwin-arm64" },
  linux: { x64: "linux-x64-gnu", arm64: "linux-arm64-gnu" },
};
const triple = (TRIPLES[process.platform] || {})[process.arch] || process.platform + "-" + process.arch;
const BINARY = path.join(__dirname, "genoid." + triple + ".node");
const NATIVE_EXT = { win32: "dll", darwin: "dylib" }[process.platform] || "so";

if (!fs.existsSync(BINARY)) {
  console.log("bridge binary missing for " + triple + "; building with cargo...");
  execSync("cargo build -p genoid-napi", { cwd: path.join(__dirname, "..", ".."), stdio: "inherit" });
  fs.copyFileSync(
    path.join(__dirname, "..", "..", "target", "debug", "genoid_napi." + NATIVE_EXT),
    BINARY
  );
}

const binding = require(BINARY);

const DBKEY_LAYOUT = {
  name: "dbkey",
  fields: [
    { name: "timestamp", start: 0, length: 48, type: "timestamp-ms" },
    { name: "shard", start: 52, length: 8, type: "shard", constraint: { allowed: [1, 2, 3, 4, 5] } },
    { name: "counter", start: 66, length: 16, type: "counter", constraint: { monotonic: true } }
  ]
};

const MULTITENANT_LAYOUT = {
  name: "multitenant",
  fields: [
    { name: "tenant", start: 0, length: 12, type: "shard", constraint: { allowed: [1, 2, 3, 4, 5, 6, 7, 8] } },
    { name: "region", start: 52, length: 8, type: "shard", constraint: { allowed: [1, 2, 3, 4] } }
  ]
};

const EVENTSOURCING_LAYOUT = {
  name: "eventsourcing",
  fields: [
    { name: "stream", start: 0, length: 16, type: "node" },
    { name: "seq", start: 66, length: 24, type: "counter", constraint: { monotonic: true } }
  ]
};

const CONFORMANCE_LAYOUT = {
  name: "conformance",
  fields: [
    { name: "window", start: 0, length: 12, type: "shard", constraint: { min: 100, max: 4999 } },
    { name: "kind", start: 12, length: 4, type: "fixed", value: 9 },
    { name: "wide", start: 66, length: 40, type: "random" }
  ]
};

const asJson = (layout) => (typeof layout === "string" ? layout : JSON.stringify(layout));

module.exports = {
  genGenoID: binding.genGenoID,
  genV4Native: binding.genV4Native,
  genV7: binding.genV7,
  genHashUUID: binding.genHashUUID,
  genMathRandom: binding.genMathRandom,
  toUuidString: (bytes) => binding.toUuidString(bytes),
  uuidToBytes: (uuid) => Buffer.from(binding.uuidToBytes(uuid)),
  genStructuredGenoID: (layout) => binding.genStructuredGenoID(asJson(layout)),
  readStructured: (id, layout) => JSON.parse(binding.readStructured(id, asJson(layout))),
  DBKEY_LAYOUT,
  MULTITENANT_LAYOUT,
  EVENTSOURCING_LAYOUT,
  CONFORMANCE_LAYOUT
};
