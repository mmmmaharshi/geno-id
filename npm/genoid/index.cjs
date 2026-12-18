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

const warn = (msg) => console.warn(`genoid: ${msg}`);

const toUuidString = (bytes) => {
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
  return call(wasm.toUuidString, arr);
};

const genStructuredMany = (layout, n) => {
  if (!Number.isInteger(n) || n < 0) {
    throw new Error(`genStructuredMany: n must be a non-negative integer, got ${String(n)}`);
  }
  return call(wasm.genStructuredMany, layout, n);
};

const genJointMany = (layout, n) => {
  if (!Number.isInteger(n) || n < 0) {
    throw new Error(`genJointMany: n must be a non-negative integer, got ${String(n)}`);
  }
  return call(wasm.genJointMany, layout, n);
};

const validateLayout = (layout) => {
  try {
    return wasm.validateLayout(layout) === true;
  } catch {
    return false;
  }
};

const genRelationalGenoID = (layout) => call(wasm.genRelationalGenoID, layout);

const verifyRelationalGenoID = (id, layout) => {
  try {
    return wasm.verifyRelationalGenoID(id, layout) === true;
  } catch {
    return false;
  }
};

const validateRelationalLayout = (layout) => {
  try {
    return wasm.validateRelationalLayout(layout) === true;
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

class LayoutBuilder {
  constructor(name, complete) {
    if (typeof name !== "string" || name.length === 0) {
      throw new Error("layout builder: layout name must be a non-empty string");
    }
    this._name = name;
    this._complete = complete;
    this.fields = [];
  }
  _add(field) { this.fields.push(field); return this; }
  _check(name, start, length) {
    if (typeof name !== "string" || name.length === 0) throw new Error("layout builder: field name must be a non-empty string");
    if (!Number.isInteger(start) || start < 0 || !Number.isInteger(length) || length < 1) throw new Error(`layout builder: field "${name}" needs start >= 0 and length >= 1`);
  }
  timestamp(name, start, length = 48) { this._check(name, start, length); return this._add({ name, start, length, type: "timestamp-ms" }); }
  shard(name, start, length, allowed) { this._check(name, start, length); return this._add({ name, start, length, type: "shard", ...(Array.isArray(allowed) ? { constraint: { allowed: [...allowed] } } : {}) }); }
  counter(name, start, length) { this._check(name, start, length); return this._add({ name, start, length, type: "counter", constraint: { monotonic: true } }); }
  fixed(name, start, length, value) { this._check(name, start, length); if (!Number.isInteger(value) || value < 0) throw new Error(`layout builder: fixed field "${name}" needs an integer value >= 0`); return this._add({ name, start, length, type: "fixed", value }); }
  random(name, start, length) { this._check(name, start, length); return this._add({ name, start, length, type: "random" }); }
  node(name, start, length) { this._check(name, start, length); return this._add({ name, start, length, type: "node" }); }
  mac(name, start, length) { this._check(name, start, length); return this._add({ name, start, length, type: "mac" }); }
  encrypted(name, start, length) { this._check(name, start, length); return this._add({ name, start, length, type: "encrypted" }); }
  build() { return this._complete(this._name, this.fields); }
}

const completeLayout = (name, fields) => call(wasm.completeLayout, name, fields);

const keyBytes = (key) => (key instanceof Uint8Array ? key : Uint8Array.from(key));
const genRelationalSealed = (layout, key) => call(wasm.genRelationalSealed, layout, keyBytes(key));
const verifyRelationalSealed = (id, layout, key) => {
  try {
    return wasm.verifyRelationalSealed(id, layout, keyBytes(key)) === true;
  } catch {
    return false;
  }
};
const seal = (id, layout, key) => call(wasm.seal, id, layout, keyBytes(key));
const verify = (id, layout, key) => call(wasm.verify, id, layout, keyBytes(key));
const mask = (id, layout, key) => call(wasm.mask, id, layout, keyBytes(key));
const unmask = (id, layout, key) => call(wasm.unmask, id, layout, keyBytes(key));
const maskFresh = (id, layout, key) => {
  const [masked, nonce] = call(wasm.maskFresh, id, layout, keyBytes(key));
  return { id: masked, nonce: new Uint8Array(nonce) };
};
const unmaskWithNonce = (id, layout, key, nonce) =>
  call(wasm.unmaskWithNonce, id, layout, keyBytes(key), nonce instanceof Uint8Array ? nonce : Uint8Array.from(nonce));
const hmacSha256 = (data, key) => {
  const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
  return call(wasm.hmacSha256, bytes, keyBytes(key));
};

class DistributedGenerator {
  constructor(layout, nodeId, allocator, blockSize = 1024, leaseTtlMs = 30000) {
    try {
      this.inner = new wasm.DistributedGenerator(layout, nodeId, allocator, blockSize, leaseTtlMs);
    } catch (e) {
      throw asError(e);
    }
  }
  nextIdAt(now = Date.now()) {
    try { return this.inner.nextIdAt(now); } catch (e) { throw asError(e); }
  }
  nextId() {
    try { return this.inner.nextId(); } catch (e) { throw asError(e); }
  }
  hybridNow() { return JSON.parse(this.inner.hybridNow()); }
  observe(remote, now = Date.now()) { return JSON.parse(this.inner.observe(remote, now)); }
  leases() { return JSON.parse(this.inner.leasesJson()); }
}

const api = {
  genGenoID: () => wasm.genGenoID(),
  genV4Native: () => wasm.genV4Native(),
  genV7: () => wasm.genV7(),
  genHashUUID: () => wasm.genHashUUID(),
  genMathRandom: () => wasm.genMathRandom(),
  toUuidString,
  uuidToBytes: (uuid) => call(wasm.uuidToBytes, uuid),
  genStructuredGenoID: (layout) => call(wasm.genStructuredGenoID, layout),
  genStructuredMany,
  genJointGenoID: (layout) => call(wasm.genJointGenoID, layout),
  genJointMany,
  readStructured: (id, layout) => call(wasm.readStructured, id, layout),
  readStructuredBigInt: (id, layout) => {
    const json = call(wasm.readStructuredBigInt, id, layout);
    return Object.fromEntries(Object.entries(JSON.parse(json)).map(([k, v]) => [k, BigInt(v)]));
  },
  completeLayout,
  validateLayout,
  StructuredIdGenerator: wasm.StructuredIdGenerator,
  RelationalIdGenerator: wasm.RelationalIdGenerator,
  LocalCounterAllocator: wasm.LocalCounterAllocator,
  genRelationalGenoID,
  genRelationalSealed,
  verifyRelationalGenoID,
  verifyRelationalSealed,
  validateRelationalLayout,
  seal,
  verify,
  mask,
  unmask,
  maskFresh,
  unmaskWithNonce,
  hmacSha256,
  DistributedGenerator,
  getStructuredGenerationMode: () => wasm.getStructuredGenerationMode(),
  validate,
  version,
  init: async () => true,
  layout: (name) => new LayoutBuilder(name, completeLayout),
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
      { name: "window", start: 0, length: 16, type: "shard", constraint: { min: 100, max: 4999 } },
      { name: "kind", start: 16, length: 4, type: "fixed", value: 9 },
      { name: "wide", start: 66, length: 40, type: "random" },
    ],
  },
  RELATIONAL_LAYOUT: {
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
  },
};

api.frontier = Object.freeze({
  generateUuid: api.genGenoID,
  StructuredIdGenerator: api.StructuredIdGenerator,
  readStructuredFields: api.readStructured,
  completeLayout: api.completeLayout,
  validateLayout: api.validateLayout,
  sampleLayout: () => JSON.parse(JSON.stringify(api.DBKEY_LAYOUT)),
  init: api.init,
  NIL: api.NIL,
  MAX: api.MAX,
  relational: Object.freeze({
    RelationalIdGenerator: api.RelationalIdGenerator,
    verifyRelationalId: api.verifyRelationalGenoID,
    verifyRelationalIdSealed: api.verifyRelationalSealed,
    validateRelationalLayout: api.validateRelationalLayout,
  }),
  security: Object.freeze({
    seal: api.seal,
    verify: api.verify,
    mask: api.mask,
    unmask: api.unmask,
    maskFresh: api.maskFresh,
    unmaskWithNonce: api.unmaskWithNonce,
  }),
  distributed: Object.freeze({ DistributedGenerator: api.DistributedGenerator, LocalCounterAllocator: api.LocalCounterAllocator }),
});

module.exports = {
  generateUuid: () => wasm.genGenoID(),
  generateUuidV4: () => wasm.genV4Native(),
  generateUuidV7: () => wasm.genV7(),
  toUuidString,
  uuidToBytes: (uuid) => call(wasm.uuidToBytes, uuid),
  generateStructuredId: (layout) => call(wasm.genStructuredGenoID, layout),
  generateStructuredIds: (layout, n) => {
    if (!Number.isInteger(n) || n < 0) {
      throw new Error(`generateStructuredIds: n must be a non-negative integer, got ${String(n)}`);
    }
    return call(wasm.genStructuredMany, layout, n);
  },
  readStructuredFields: (id, layout) => call(wasm.readStructured, id, layout),
  readStructuredFieldsBigInt: (id, layout) => {
    const json = call(wasm.readStructuredBigInt, id, layout);
    return Object.fromEntries(Object.entries(JSON.parse(json)).map(([k, v]) => [k, BigInt(v)]));
  },
  completeLayout,
  validateLayout,
  verifyRelationalId: (id, layout) => {
    try {
      return wasm.verifyRelationalGenoID(id, layout) === true;
    } catch {
      return false;
    }
  },
  validateRelationalLayout,
  verifyRelationalIdSealed: verifyRelationalSealed,
  genRelationalSealed,
  seal,
  verify,
  mask,
  unmask,
  maskFresh,
  unmaskWithNonce,
  hmacSha256,
  DistributedGenerator,
  init: async () => true,
  layout: (name) => new LayoutBuilder(name, completeLayout),
  NIL: "00000000-0000-0000-0000-000000000000",
  MAX: "ffffffff-ffff-ffff-ffff-ffffffffffff",
  StructuredIdGenerator: wasm.StructuredIdGenerator,
  RelationalIdGenerator: wasm.RelationalIdGenerator,
  LocalCounterAllocator: wasm.LocalCounterAllocator,
  sampleLayout: () =>
    JSON.parse(
      JSON.stringify({
        name: "dbkey",
        fields: [
          { name: "timestamp", start: 0, length: 48, type: "timestamp-ms" },
          { name: "shard", start: 52, length: 8, type: "shard", constraint: { allowed: [1, 2, 3, 4, 5] } },
          { name: "counter", start: 66, length: 16, type: "counter", constraint: { monotonic: true } },
        ],
      }),
    ),
  sampleRelationalLayout: () =>
    JSON.parse(
      JSON.stringify({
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
      }),
    ),
  validate,
  version,
};