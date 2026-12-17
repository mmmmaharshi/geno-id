// GenoID npm entry for browsers and bundlers: engine loads asynchronously.
// Await init() once after import; sync calls before that throw a clear Error.
import wasmInit, {
  genGenoID as wasmGenGenoID,
  genV4Native as wasmGenV4Native,
  genV7 as wasmGenV7,
  genHashUUID as wasmGenHashUUID,
  genMathRandom as wasmGenMathRandom,
  toUuidString as wasmToUuidString,
  uuidToBytes as wasmUuidToBytes,
  genStructuredGenoID as wasmGenStructuredGenoID,
  genStructuredMany as wasmGenStructuredMany,
  genJointGenoID as wasmGenJointGenoID,
  genJointMany as wasmGenJointMany,
  genRelationalGenoID as wasmGenRelationalGenoID,
  genRelationalSealed as wasmGenRelationalSealed,
  verifyRelationalGenoID as wasmVerifyRelationalGenoID,
  verifyRelationalSealed as wasmVerifyRelationalSealed,
  validateRelationalLayout as wasmValidateRelationalLayout,
  readStructured as wasmReadStructured,
  readStructuredBigInt as wasmReadStructuredBigInt,
  completeLayout as wasmCompleteLayout,
  validateLayout as wasmValidateLayout,
  getStructuredGenerationMode as wasmGetMode,
  seal as wasmSeal,
  verify as wasmVerify,
  mask as wasmMask,
  unmask as wasmUnmask,
  hmacSha256 as wasmHmacSha256,
  DistributedGenerator as WasmDistributedGenerator,
} from "./wasm/genoid_wasm.js";
import { createLayoutBuilder } from "./builder.js";

const asError = (e) => {
  if (e instanceof Error) return e;
  const msg = typeof e === "string" ? e : e?.message ?? String(e);
  return new Error(msg);
};

let ready = false;
let loadError = null;
const readyP = wasmInit().then(
  () => { ready = true; return true; },
  (e) => { loadError = asError(e); throw loadError; },
);
export const init = () => readyP;

const ensureReady = () => {
  if (loadError) throw loadError;
  if (!ready) throw new Error("genoid: engine still loading — await init() once after import");
};

const call = (fn, ...args) => {
  ensureReady();
  try {
    return fn(...args);
  } catch (e) {
    throw asError(e);
  }
};

const warn = (msg) => console.warn(`genoid: ${msg}`);

export const genGenoID = () => call(wasmGenGenoID);
export const genV4Native = () => call(wasmGenV4Native);
export const genV7 = () => call(wasmGenV7);
export const genHashUUID = () => call(wasmGenHashUUID);
export const genMathRandom = () => call(wasmGenMathRandom);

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

export const genJointGenoID = (layout) => call(wasmGenJointGenoID, layout);

export const genJointMany = (layout, n) => {
  if (!Number.isInteger(n) || n < 0) {
    throw new Error(`genJointMany: n must be a non-negative integer, got ${String(n)}`);
  }
  return call(wasmGenJointMany, layout, n);
};

export const readStructured = (id, layout) => call(wasmReadStructured, id, layout);

export const readStructuredBigInt = (id, layout) => {
  const json = call(wasmReadStructuredBigInt, id, layout);
  return Object.fromEntries(Object.entries(JSON.parse(json)).map(([k, v]) => [k, BigInt(v)]));
};

export const completeLayout = (name, fields) => call(wasmCompleteLayout, name, fields);
export const getStructuredGenerationMode = () => call(wasmGetMode);

export const validateLayout = (layout) => {
  try {
    return wasmValidateLayout(layout) === true;
  } catch {
    return false;
  }
};

export const genRelationalGenoID = (layout) => call(wasmGenRelationalGenoID, layout);

export const verifyRelationalGenoID = (id, layout) => {
  try {
    return wasmVerifyRelationalGenoID(id, layout) === true;
  } catch {
    return false;
  }
};

export const validateRelationalLayout = (layout) => {
  try {
    return wasmValidateRelationalLayout(layout) === true;
  } catch {
    return false;
  }
};

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$|^[0-9a-f]{32}$/i;


const keyBytes = (key) => (key instanceof Uint8Array ? key : Uint8Array.from(key));
export const genRelationalSealed = (layout, key) => call(wasmGenRelationalSealed, layout, keyBytes(key));
export const verifyRelationalSealed = (id, layout, key) => {
  try {
    return wasmVerifyRelationalSealed(id, layout, keyBytes(key)) === true;
  } catch {
    return false;
  }
};
export const seal = (id, layout, key) => call(wasmSeal, id, layout, keyBytes(key));
export const verify = (id, layout, key) => call(wasmVerify, id, layout, keyBytes(key));
export const mask = (id, layout, key) => call(wasmMask, id, layout, keyBytes(key));
export const unmask = (id, layout, key) => call(wasmUnmask, id, layout, keyBytes(key));
export const hmacSha256 = (data, key) => {
  const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
  return call(wasmHmacSha256, bytes, keyBytes(key));
};

export class DistributedGenerator {
  constructor(layout, nodeId, allocator, blockSize = 1024, leaseTtlMs = 30000) {
    ensureReady();
    try {
      this.inner = new WasmDistributedGenerator(layout, nodeId, allocator, blockSize, leaseTtlMs);
    } catch (e) {
      throw asError(e);
    }
  }
  nextIdAt(now = Date.now()) {
    ensureReady();
    try { return this.inner.nextIdAt(now); } catch (e) { throw asError(e); }
  }
  nextId() {
    ensureReady();
    try { return this.inner.nextId(); } catch (e) { throw asError(e); }
  }
  hybridNow() { ensureReady(); return JSON.parse(this.inner.hybridNow()); }
  observe(remote, now = Date.now()) { ensureReady(); return JSON.parse(this.inner.observe(remote, now)); }
  leases() { ensureReady(); return JSON.parse(this.inner.leasesJson()); }
}

export const validate = (uuid) => typeof uuid === "string" && UUID_RE.test(uuid);

export const version = (uuid) => {
  if (!validate(uuid)) throw new Error(`version: invalid UUID ${String(uuid)}`);
  return parseInt(uuid.replace(/-/g, "")[12], 16);
};

export const { layout } = createLayoutBuilder((name, fields) => call(wasmCompleteLayout, name, fields));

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
    { name: "window", start: 0, length: 16, type: "shard", constraint: { min: 100, max: 4999 } },
    { name: "kind", start: 16, length: 4, type: "fixed", value: 9 },
    { name: "wide", start: 66, length: 40, type: "random" },
  ],
};

export const RELATIONAL_LAYOUT = {
  name: "relational",
  fields: [
    { name: "a", start: 0, length: 4, type: "shard", constraint: { allowed: [0, 1, 2, 3] } },
    { name: "b", start: 4, length: 4, type: "shard", constraint: { allowed: [0, 1, 2, 3] } },
    { name: "c", start: 8, length: 4, type: "shard", constraint: { allowed: [0, 1, 2, 3] } },
    { name: "tag", start: 66, length: 32, type: "mac" },
  ],
  relations: [
    { name: "ab", fields: ["a", "b"], allowed: [[0, 0], [0, 1], [1, 0], [1, 2], [2, 1], [2, 3], [3, 2], [3, 3]] },
    { name: "bc", fields: ["b", "c"], allowed: [[0, 1], [0, 2], [1, 0], [1, 1], [2, 0], [2, 2], [3, 1], [3, 3]] },
  ],
};
