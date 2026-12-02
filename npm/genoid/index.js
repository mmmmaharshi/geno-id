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
  getStructuredGenerationMode as wasmGetMode,
} from "./wasm/genoid_wasm.js";

let wasmBytes = undefined;
if (typeof process !== "undefined" && process.versions && process.versions.node) {
  const { readFileSync } = await import("node:fs");
  wasmBytes = readFileSync(new URL("./wasm/genoid_wasm_bg.wasm", import.meta.url));
}
await init(wasmBytes === undefined ? undefined : { module_or_path: wasmBytes });

export const genGenoID = () => wasmGenGenoID();
export const genV4Native = () => wasmGenV4Native();
export const genV7 = () => wasmGenV7();
export const genHashUUID = () => wasmGenHashUUID();
export const genMathRandom = () => wasmGenMathRandom();
export const toUuidString = (bytes) => wasmToUuidString(bytes);
export const uuidToBytes = (uuid) => wasmUuidToBytes(uuid);
export const genStructuredGenoID = (layout) => wasmGenStructuredGenoID(layout);
export const genStructuredMany = (layout, n) => wasmGenStructuredMany(layout, n);
export const readStructured = (id, layout) => wasmReadStructured(id, layout);
export const completeLayout = (name, fields) => wasmCompleteLayout(name, fields);
export const getStructuredGenerationMode = () => wasmGetMode();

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
