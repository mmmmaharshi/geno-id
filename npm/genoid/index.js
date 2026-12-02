// Portable GenoID npm entry: WebAssembly engine, no per-platform native build.
// Works in Node (>=16, top-level await), bundlers, and browsers served over http.
import init, {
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
  completeLayout as wasmCompleteLayout,
  validateLayout as wasmValidateLayout,
  getStructuredGenerationMode as wasmGetMode,
} from "./wasm/genoid_wasm.js";

let wasmBytes = undefined;
if (typeof process !== "undefined" && process.versions && process.versions.node) {
  const { readFileSync } = await import("node:fs");
  wasmBytes = readFileSync(new URL("./wasm/genoid_wasm_bg.wasm", import.meta.url));
}
await init(wasmBytes === undefined ? undefined : { module_or_path: wasmBytes });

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

export const genGenoID = () => wasmGenGenoID();
export const genV4Native = () => wasmGenV4Native();
export const genV7 = () => wasmGenV7();
export const genHashUUID = () => wasmGenHashUUID();
export const genMathRandom = () => wasmGenMathRandom();

export const toUuidString = (bytes) => {
  if (typeof bytes === "string" || bytes == null) {
    throw new Error("toUuidString: expected 16 bytes (0-255), got non-bytes input");
  }
  const arr = bytes instanceof Uint8Array ? bytes : Uint8Array.from(bytes);
  if (arr.length !== 16 || arr.some((b) => !Number.isInteger(b) || b < 0 || b > 255)) {
    throw new Error(`toUuidString: expected 16 bytes (0-255), got length ${arr.length}`);
  }
  return call(wasmToUuidString, arr);
};

export const uuidToBytes = (uuid) => call(wasmUuidToBytes, uuid);
export const genStructuredGenoID = (layout) => call(wasmGenStructuredGenoID, layout);

export const genStructuredMany = (layout, n) => {
  if (!Number.isInteger(n) || n < 0 || n > 1_000_000) {
    throw new Error(`genStructuredMany: n must be an integer 0..1000000, got ${String(n)}`);
  }
  return call(wasmGenStructuredMany, layout, n);
};

export const readStructured = (id, layout) => call(wasmReadStructured, id, layout);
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
