'use strict';
// Synchronous CJS entry: initializes the same .wasm binary inline via initSync.
// The ESM entry (index.js) stays the primary path for bundlers and browsers.
const fs = require("node:fs");
const path = require("node:path");
const wasm = require("./wasm/genoid_wasm.js");

const bytes = fs.readFileSync(path.join(__dirname, "wasm", "genoid_wasm_bg.wasm"));
wasm.initSync({ module: bytes });

const asError = (e) => {
  if (e instanceof Error) return e;
  const msg = typeof e === "string" ? e : e?.message ?? String(e);
  return new Error(msg);
};

const call = (fn, ...args) => {
  try {
    return fn(...args);
  } catch (e) {
    throw asError(e);
  }
};

const toUuidString = (bytes) => {
  if (typeof bytes === "string" || bytes == null) {
    throw new Error("toUuidString: expected 16 bytes (0-255), got non-bytes input");
  }
  const arr = bytes instanceof Uint8Array ? bytes : Uint8Array.from(bytes);
  if (arr.length !== 16 || arr.some((b) => !Number.isInteger(b) || b < 0 || b > 255)) {
    throw new Error(`toUuidString: expected 16 bytes (0-255), got length ${arr.length}`);
  }
  return call(wasm.toUuidString, arr);
};

const genStructuredMany = (layout, n) => {
  if (!Number.isInteger(n) || n < 0 || n > 1_000_000) {
    throw new Error(`genStructuredMany: n must be an integer 0..1000000, got ${String(n)}`);
  }
  return call(wasm.genStructuredMany, layout, n);
};

const validateLayout = (layout) => {
  try {
    return wasm.validateLayout(layout) === true;
  } catch {
    return false;
  }
};

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$|^[0-9a-f]{32}$/i;
const validate = (uuid) => typeof uuid === "string" && UUID_RE.test(uuid);
const version = (uuid) => {
  if (!validate(uuid)) throw new Error(`version: invalid UUID ${String(uuid)}`);
  return parseInt(uuid.replace(/-/g, "")[12], 16);
};

module.exports = {
  genGenoID: () => wasm.genGenoID(),
  genV4Native: () => wasm.genV4Native(),
  genV7: () => wasm.genV7(),
  genHashUUID: () => wasm.genHashUUID(),
  genMathRandom: () => wasm.genMathRandom(),
  toUuidString,
  uuidToBytes: (uuid) => call(wasm.uuidToBytes, uuid),
  genStructuredGenoID: (layout) => call(wasm.genStructuredGenoID, layout),
  genStructuredMany,
  readStructured: (id, layout) => call(wasm.readStructured, id, layout),
  completeLayout: (name, fields) => call(wasm.completeLayout, name, fields),
  validateLayout,
  getStructuredGenerationMode: () => wasm.getStructuredGenerationMode(),
  validate,
  version,
  NIL: "00000000-0000-0000-0000-000000000000",
  MAX: "ffffffff-ffff-ffff-ffff-ffffffffffff",
  DBKEY_LAYOUT: {
    name: "dbkey",
    fields: [
      { name: "timestamp", start: 0, length: 48, type: "timestamp-ms" },
      { name: "shard", start: 52, length: 8, type: "shard", constraint: { allowed: [1, 2, 3, 4, 5] } },
      { name: "counter", start: 66, length: 16, type: "counter", constraint: { monotonic: true } },
    ],
  },
  MULTITENANT_LAYOUT: {
    name: "multitenant",
    fields: [
      { name: "tenant", start: 0, length: 12, type: "shard", constraint: { allowed: [1, 2, 3, 4, 5, 6, 7, 8] } },
      { name: "region", start: 52, length: 8, type: "shard", constraint: { allowed: [1, 2, 3, 4] } },
    ],
  },
  EVENTSOURCING_LAYOUT: {
    name: "eventsourcing",
    fields: [
      { name: "stream", start: 0, length: 16, type: "node" },
      { name: "seq", start: 66, length: 24, type: "counter", constraint: { monotonic: true } },
    ],
  },
  CONFORMANCE_LAYOUT: {
    name: "conformance",
    fields: [
      { name: "window", start: 0, length: 12, type: "shard", constraint: { min: 100, max: 4999 } },
      { name: "kind", start: 12, length: 4, type: "fixed", value: 9 },
      { name: "wide", start: 66, length: 40, type: "random" },
    ],
  },
};
