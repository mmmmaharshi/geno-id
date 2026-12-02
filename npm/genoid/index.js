// GenoID npm entry for Node (ESM): synchronous init via initSync, no top-level await.
// Bundlers and browsers resolve index.browser.js through the "browser" export condition.
import { readFileSync } from "node:fs";
import {
  initSync as wasmInitSync,
  genGenoID as wasmGenGenoID,
  genV4Native as wasmGenV4Native,
  genV7 as wasmGenV7,
  genHashUUID as wasmGenHashUUID,
  genMathRandom as wasmGenMathRandom,
  toUuidString as wasmToUuidString,
  uuidToBytes as wasmUuidToBytes,
  genStructuredGenoID as wasmGenStructuredGenoID,
  genStructuredMany as wasmGenStructuredMany,
  readStructured as wasmReadStructured,
  readStructuredBigInt as wasmReadStructuredBigInt,
  completeLayout as wasmCompleteLayout,
  validateLayout as wasmValidateLayout,
  getStructuredGenerationMode as wasmGetMode,
} from "./wasm/genoid_wasm.js";
import { createLayoutBuilder } from "./builder.js";

wasmInitSync({ module: readFileSync(new URL("./wasm/genoid_wasm_bg.wasm", import.meta.url)) });
export const init = async () => true;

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

const warn = (msg) => console.warn(`genoid: ${msg}`);

export const genGenoID = () => wasmGenGenoID();
export const genV4Native = () => wasmGenV4Native();
export const genV7 = () => wasmGenV7();
export const genHashUUID = () => wasmGenHashUUID();
export const genMathRandom = () => wasmGenMathRandom();

export const toUuidString = (bytes) => {
  if (typeof bytes === "string" || bytes == null) {
    throw new Error("toUuidString: expected bytes, got non-bytes input");
  }
  let arr = bytes instanceof Uint8Array ? bytes : Uint8Array.from(bytes);
  if (!(bytes instanceof Uint8Array)) warn("coercing input to Uint8Array");
  if (arr.some((b) => !Number.isInteger(b) || b < 0 || b > 255)) {
    throw new Error("toUuidString: bytes must be integers 0-255");
  }
  if (arr.length < 16) {
    throw new Error(`toUuidString: expected at least 16 bytes, got ${arr.length}`);
  }
  if (arr.length > 16) {
    warn(`truncating ${arr.length} bytes to 16`);
    arr = arr.slice(0, 16);
  }
  return call(wasmToUuidString, arr);
};

export const uuidToBytes = (uuid) => call(wasmUuidToBytes, uuid);
export const genStructuredGenoID = (layout) => call(wasmGenStructuredGenoID, layout);

export const genStructuredMany = (layout, n) => {
  if (!Number.isInteger(n) || n < 0) {
    throw new Error(`genStructuredMany: n must be a non-negative integer, got ${String(n)}`);
  }
  return call(wasmGenStructuredMany, layout, n);
};

export const readStructured = (id, layout) => call(wasmReadStructured, id, layout);

export const readStructuredBigInt = (id, layout) => {
  const json = call(wasmReadStructuredBigInt, id, layout);
  return Object.fromEntries(Object.entries(JSON.parse(json)).map(([k, v]) => [k, BigInt(v)]));
};

export const completeLayout = (name, fields) => call(wasmCompleteLayout, name, fields);
export const getStructuredGenerationMode = () => wasmGetMode();

export const validateLayout = (layout) => {
  try {
    return wasmValidateLayout(layout) === true;
  } catch {
    return false;
  }
};

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$|^[0-9a-f]{32}$/i;

export const validate = (uuid) => typeof uuid === "string" && UUID_RE.test(uuid);

export const version = (uuid) => {
  if (!validate(uuid)) throw new Error(`version: invalid UUID ${String(uuid)}`);
  return parseInt(uuid.replace(/-/g, "")[12], 16);
};

export const NIL = "00000000-0000-0000-0000-000000000000";
export const MAX = "ffffffff-ffff-ffff-ffff-ffffffffffff";

export const { layout } = createLayoutBuilder(completeLayout);

export const DBKEY_LAYOUT = {
  name: "dbkey",
  fields: [
    { name: "timestamp", start: 0, length: 48, type: "timestamp-ms" },
    { name: "shard", start: 52, length: 8, type: "shard", constraint: { allowed: [1, 2, 3, 4, 5] } },
    { name: "counter", start: 66, length: 16, type: "counter", constraint: { monotonic: true } },
  ],
};

export const MULTITENANT_LAYOUT = {
  name: "multitenant",
  fields: [
    { name: "tenant", start: 0, length: 12, type: "shard", constraint: { allowed: [1, 2, 3, 4, 5, 6, 7, 8] } },
    { name: "region", start: 52, length: 8, type: "shard", constraint: { allowed: [1, 2, 3, 4] } },
  ],
};

export const EVENTSOURCING_LAYOUT = {
  name: "eventsourcing",
  fields: [
    { name: "stream", start: 0, length: 16, type: "node" },
    { name: "seq", start: 66, length: 24, type: "counter", constraint: { monotonic: true } },
  ],
};

export const CONFORMANCE_LAYOUT = {
  name: "conformance",
  fields: [
    { name: "window", start: 0, length: 12, type: "shard", constraint: { min: 100, max: 4999 } },
    { name: "kind", start: 12, length: 4, type: "fixed", value: 9 },
    { name: "wide", start: 66, length: 40, type: "random" },
  ],
};
