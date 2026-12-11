// Bridge smoke test: exercises the ESM wrapper (historical import names).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  genGenoID,
  genV4Native,
  genV7,
  genHashUUID,
  genMathRandom,
  toUuidString,
  uuidToBytes,
  genStructuredGenoID,
  genStructuredMany,
  genRelationalGenoID,
  genRelationalSealed,
  verifyRelationalGenoID,
  verifyRelationalSealed,
  validateRelationalLayout,
  readStructured,
  readStructuredBigInt,
  completeLayout,
  validateLayout,
  layout,
  init,
  validate,
  version,
  NIL,
  MAX,
  DBKEY_LAYOUT,
  MULTITENANT_LAYOUT,
  CONFORMANCE_LAYOUT,
  RELATIONAL_LAYOUT,
  seal,
  verify,
  mask,
  unmask,
  hmacSha256,
  DistributedGenerator,
} from "./index.js";

const V8 = /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
assert.match(genGenoID(), V8, "genGenoID v8");
assert.match(genV4Native(), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "v4");
assert.match(genV7(), /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "v7");
assert.match(genHashUUID(), /^[0-9a-f]{8}-[0-9a-f]{4}-5[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "hash v5");
assert.match(genMathRandom(), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "mr v4");

const id = genGenoID();
const bytes = uuidToBytes(id);
assert.equal(bytes.length, 16);
assert.equal(toUuidString(bytes), id, "round-trip");

for (let i = 0; i < 200; i++) {
  const s = genStructuredGenoID(DBKEY_LAYOUT);
  assert.match(s, V8, "structured v8");
  const f = readStructured(s, DBKEY_LAYOUT);
  assert.ok(Number.isInteger(f.shard) && f.shard >= 1 && f.shard <= 5, "shard in 1..5, got " + f.shard);
  assert.ok(Number.isInteger(f.counter) && f.counter >= 0 && f.counter < 65536, "counter u16");
}
const t = genStructuredGenoID(MULTITENANT_LAYOUT);
const tf = readStructured(t, MULTITENANT_LAYOUT);
assert.ok(tf.tenant >= 1 && tf.tenant <= 8, "tenant range");

const partial = {
  name: "mine",
  fields: [{ name: "tenant", start: 0, length: 12, type: "shard", constraint: { allowed: [1, 2, 3] } }],
};
const completed = completeLayout("mine", partial.fields);
assert.equal(completed.name, "mine");
assert.ok(completed.fields.length > 1, "gaps filled with random fields");
const cid = genStructuredGenoID(completed);
assert.match(cid, V8, "completed layout generates v8");
assert.ok([1, 2, 3].includes(readStructured(cid, completed).tenant), "tenant constraint holds");

assert.throws(() => readStructured("not-a-uuid", DBKEY_LAYOUT), /./, "bad uuid rejected");

const batch = genStructuredMany(DBKEY_LAYOUT, 1000);
assert.equal(batch.length, 1000);
for (const s of batch) assert.match(s, V8, "batch v8");
const counters = batch.map((s) => readStructured(s, DBKEY_LAYOUT).counter);
for (let i = 1; i < counters.length; i++) {
  assert.equal(counters[i], (counters[i - 1] + 1) % 65536, "counters advance +1 across batch");
}
assert.deepEqual(genStructuredMany(DBKEY_LAYOUT, 0), [], "empty batch");
assert.equal(genStructuredMany(JSON.stringify(DBKEY_LAYOUT), 5).length, 5, "JSON string layout");
assert.equal(genStructuredMany({ layout: DBKEY_LAYOUT }, 5).length, 5, "{layout} wrapper");
assert.throws(() => genStructuredMany(DBKEY_LAYOUT, 1_000_001), /too large/, "engine safety cap reports cleanly");

// error contract: everything invalid throws instanceof Error (no raw strings, no traps)
const errCases = [
  () => uuidToBytes("not-a-uuid"),
  () => toUuidString(new Uint8Array(15)),
  () => toUuidString("0123456789abcdef"),
  () => readStructured(genGenoID(), { name: "bad", fields: [{ name: "s", start: 120, length: 16, type: "shard" }] }),
  () => completeLayout("oob", [{ name: "s", start: 120, length: 16, type: "shard" }]),
  () => completeLayout("overlap", [{ name: "a", start: 0, length: 16, type: "random" }, { name: "b", start: 8, length: 16, type: "random" }]),
  () => completeLayout("nibble", [{ name: "v", start: 48, length: 4, type: "fixed", value: 15 }]),
  () => genStructuredMany(DBKEY_LAYOUT, 2.5),
  () => genStructuredMany(DBKEY_LAYOUT, -1),
  () => genStructuredMany(DBKEY_LAYOUT, NaN),
];
const trunc = toUuidString(new Uint8Array(18));
assert.equal(trunc, "00000000-0000-0000-0000-000000000000", "18 zero bytes truncate to zero UUID");
for (const [i, fn] of errCases.entries()) {
  let e = null;
  try { fn(); } catch (err) { e = err; }
  assert.ok(e instanceof Error, "case " + i + " must throw Error");
}
// validate / version / sentinels
assert.equal(validate(genGenoID()), true);
assert.equal(validate("not-a-uuid"), false);
assert.equal(validate(12345), false);
assert.equal(validate("0102030405060708090a0b0c0d0e0f10"), true);
assert.equal(version(genV4Native()), 4);
assert.equal(version(genV7()), 7);
assert.equal(version(genHashUUID()), 5);
assert.throws(() => version("nope"), /invalid UUID/);
assert.equal(NIL, "00000000-0000-0000-0000-000000000000");
assert.equal(MAX, "ffffffff-ffff-ffff-ffff-ffffffffffff");
assert.equal(validateLayout(DBKEY_LAYOUT), true);
assert.equal(validateLayout({ name: "x", fields: [{ name: "s", start: 120, length: 16, type: "shard" }] }), false);
assert.equal(validateLayout("garbage"), false);

// relational layouts: overlapping relations, exact generation, sealed integrity
const abPairs = new Set(["0,0", "0,1", "1,0", "1,2", "2,1", "2,3", "3,2", "3,3"]);
const bcPairs = new Set(["0,1", "0,2", "1,0", "1,1", "2,0", "2,2", "3,1", "3,3"]);
for (let i = 0; i < 200; i++) {
  const r = genRelationalGenoID(RELATIONAL_LAYOUT);
  assert.match(r, V8, "relational v8");
  assert.equal(verifyRelationalGenoID(r, RELATIONAL_LAYOUT), true, "relational verifies");
  const f = readStructured(r, RELATIONAL_LAYOUT);
  assert.ok(abPairs.has(`${f.a},${f.b}`), `relation ab violated: ${f.a},${f.b}`);
  assert.ok(bcPairs.has(`${f.b},${f.c}`), `relation bc violated: ${f.b},${f.c}`);
}
assert.match(genRelationalGenoID(JSON.stringify(RELATIONAL_LAYOUT)), V8, "relational JSON string");
assert.match(genRelationalGenoID({ layout: RELATIONAL_LAYOUT }), V8, "relational wrapper");
assert.equal(validateRelationalLayout(RELATIONAL_LAYOUT), true);
assert.equal(validateRelationalLayout({
  name: "contradiction",
  fields: RELATIONAL_LAYOUT.fields,
  relations: [
    { name: "ab", fields: ["a", "b"], allowed: [[0, 0]] },
    { name: "bc", fields: ["b", "c"], allowed: [[0, 1]] },
    { name: "ac", fields: ["a", "c"], allowed: [[1, 1]] },
  ],
}), false, "contradictory relations rejected");
const relKey = new Uint8Array(32).fill(11);
const relSealed = genRelationalSealed(RELATIONAL_LAYOUT, relKey);
assert.equal(verifyRelationalSealed(relSealed, RELATIONAL_LAYOUT, relKey), true, "relational seal verifies");
assert.equal(verifyRelationalGenoID(relSealed, RELATIONAL_LAYOUT), true, "sealed relations hold");
const relBad = uuidToBytes(relSealed);
relBad[0] ^= 1;
assert.equal(verifyRelationalSealed(toUuidString(relBad), RELATIONAL_LAYOUT, relKey), false, "relational tamper rejected");

// export parity: node ESM, browser ESM, and CJS expose the same surface
const EXPECTED_FNS = ["genGenoID","genV4Native","genV7","genHashUUID","genMathRandom","toUuidString","uuidToBytes","genStructuredGenoID","genStructuredMany","genRelationalGenoID","genRelationalSealed","verifyRelationalGenoID","verifyRelationalSealed","validateRelationalLayout","readStructured","readStructuredBigInt","completeLayout","validateLayout","getStructuredGenerationMode","validate","version","init","layout"];
const EXPECTED_CONSTS = ["NIL","MAX","DBKEY_LAYOUT","MULTITENANT_LAYOUT","EVENTSOURCING_LAYOUT","CONFORMANCE_LAYOUT","RELATIONAL_LAYOUT"];
const esmNs = await import("./index.js");
for (const f of [...EXPECTED_FNS, ...EXPECTED_CONSTS]) assert.ok(esmNs[f] !== undefined, `esm exports ${f}`);
const browserSrc = readFileSync(new URL("./index.browser.js", import.meta.url), "utf8");
for (const f of [...EXPECTED_FNS, ...EXPECTED_CONSTS]) assert.ok(browserSrc.includes(`export const ${f}`) || browserSrc.includes(`{ ${f} }`), `browser exports ${f}`);
const { createRequire } = await import("node:module");
const cjs = createRequire(import.meta.url)("./index.cjs");
for (const f of [...EXPECTED_FNS, ...EXPECTED_CONSTS]) assert.ok(cjs[f] !== undefined, `cjs exports ${f}`);

for (const [i, fn] of errCases.entries()) {
  let e = null;
  try { fn(); } catch (err) { e = err; }
  assert.ok(e instanceof Error, "case " + i + " must throw Error");
}
// validate / version / sentinels
assert.equal(validate(genGenoID()), true);
assert.equal(validate("not-a-uuid"), false);
assert.equal(validate(12345), false);
assert.equal(validate("0102030405060708090a0b0c0d0e0f10"), true);
assert.equal(version(genV4Native()), 4);
assert.equal(version(genV7()), 7);
assert.equal(version(genHashUUID()), 5);
assert.throws(() => version("nope"), /invalid UUID/);
assert.equal(NIL, "00000000-0000-0000-0000-000000000000");
assert.equal(MAX, "ffffffff-ffff-ffff-ffff-ffffffffffff");
assert.equal(validateLayout(DBKEY_LAYOUT), true);
assert.equal(validateLayout({ name: "x", fields: [{ name: "s", start: 120, length: 16, type: "shard" }] }), false);
assert.equal(validateLayout("garbage"), false);
assert.equal(validateLayout({ name: "x", fields: [{ name: "s", start: 0, length: 8, type: "shard", constraint: { allowed: [300] } }] }), false, "out-of-width allowed rejected");
assert.equal(validateLayout({ name: "x", fields: [{ name: "c", start: 0, length: 8, type: "counter" }] }), false, "counter without monotonic rejected");

// BigInt reads: exact integers, same fields as readStructured
const bigSample = genStructuredGenoID(CONFORMANCE_LAYOUT);
const bigMap = readStructuredBigInt(bigSample, CONFORMANCE_LAYOUT);
assert.equal(typeof bigMap.wide, "bigint", "wide field is bigint");
assert.equal(bigMap.kind, 9n, "fixed field exact");
assert.equal(bigMap.wide, BigInt(readStructured(bigSample, CONFORMANCE_LAYOUT).wide), "matches number read where safe");
assert.ok(bigMap.window >= 100n && bigMap.window <= 4999n, "range window in bounds");

// Counter stall: 70k IDs at one millisecond must exhaust the 16-bit counter,
// advance the tick, and reset the counter to 0, never wrap in place.
const many = genStructuredMany(DBKEY_LAYOUT, 70_000);
const ticks = new Set();
let resets = 0;
let prev = null;
for (const id of many) {
  const m = readStructured(id, DBKEY_LAYOUT);
  const ts = m.timestamp;
  const c = m.counter;
  ticks.add(ts);
  if (prev) {
    assert.ok(ts > prev.ts || (ts === prev.ts && c > prev.c), "monotonic (timestamp, counter)");
    if (ts > prev.ts && c === 0) resets++;
  }
  prev = { ts, c };
}
assert.ok(ticks.size > 1, "counter exhausted to the next tick");
assert.ok(resets > 0, "counter reset to 0 on a new tick");

// builder: fluent assembly equals the hand-written layout
const built = layout("dbkey").timestamp("timestamp", 0, 48).shard("shard", 52, 8, [1, 2, 3, 4, 5]).counter("counter", 66, 16).build();
assert.deepEqual(built, completeLayout("dbkey", DBKEY_LAYOUT.fields));
assert.throws(() => layout("x").shard("s", 120, 16).build(), /exceeds|out-of-range|invalid/i, "builder defers geometry errors to build");
assert.throws(() => layout("").timestamp("t", 0, 8), /name/, "builder rejects empty names");


// secure fields: HMAC vector, seal/verify tamper detection, mask round-trip
const hmacHex = [...hmacSha256("what do ya want for nothing?", new TextEncoder().encode("Jefe"))]
  .map((b) => b.toString(16).padStart(2, "0")).join("");
assert.equal(hmacHex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
const secureLayout = layout("secure").encrypted("tenant", 52, 12).mac("tag", 66, 32).build();
const secureKey = new Uint8Array(32).fill(7);
const secureRaw = genStructuredGenoID(secureLayout);
const masked = mask(secureRaw, secureLayout, secureKey);
assert.notEqual(masked, secureRaw, "mask changes encrypted bits");
assert.equal(unmask(masked, secureLayout, secureKey), secureRaw, "mask is involutive");
const sealed = seal(masked, secureLayout, secureKey);
assert.match(sealed, V8, "sealed id stays v8");
assert.equal(verify(sealed, secureLayout, secureKey), true, "sealed verifies");
const tamperedBytes = uuidToBytes(sealed);
tamperedBytes[7] ^= 1;
assert.equal(verify(toUuidString(tamperedBytes), secureLayout, secureKey), false, "tamper detected");
assert.equal(verify(sealed, secureLayout, new Uint8Array(32).fill(8)), false, "wrong key rejected");

// distributed: two JS-hosted nodes share one synchronous allocator
function makeJsAllocator() {
  const next = {}; const seq = {}; const leases = {};
  return {
    acquire(dimension, node_id, tick, now_ms, block_size, ttl_ms) {
      next[dimension] ??= 0; seq[dimension] = (seq[dimension] ?? 0) + 1;
      const start = next[dimension]; const end = start + block_size; next[dimension] = end;
      const lease = { epoch: seq[dimension], dimension, node_id, tick, start, end_exclusive: end, expires_at_ms: now_ms + ttl_ms };
      leases[dimension + ":" + node_id] = lease;
      return { ...lease };
    },
    renew(lease, now_ms, ttl_ms) {
      const cur = leases[lease.dimension + ":" + lease.node_id];
      if (!cur || cur.epoch !== lease.epoch) throw new Error("stale lease");
      if (cur.expires_at_ms <= now_ms) throw new Error("expired lease");
      cur.expires_at_ms = now_ms + ttl_ms;
      return { ...cur };
    },
    validate(lease, now_ms) {
      const cur = leases[lease.dimension + ":" + lease.node_id];
      return !!cur && cur.epoch === lease.epoch && now_ms < cur.expires_at_ms;
    },
    release(lease) {
      delete leases[lease.dimension + ":" + lease.node_id];
      return true;
    },
  };
}
const jsAlloc = makeJsAllocator();
const distA = new DistributedGenerator(DBKEY_LAYOUT, "node-a", jsAlloc, 3, 10000);
const distB = new DistributedGenerator(DBKEY_LAYOUT, "node-b", jsAlloc, 3, 10000);
const distIds = new Set();
let distPrev = null;
for (let i = 0; i < 12; i++) {
  const a = distA.nextIdAt(1700000000000 + i);
  const b = distB.nextIdAt(1700000000000 + i);
  assert.match(a, V8); assert.match(b, V8);
  assert.ok(!distIds.has(a) && !distIds.has(b), "distributed ids unique");
  distIds.add(a); distIds.add(b);
  const ma = readStructured(a, DBKEY_LAYOUT);
  const mb = readStructured(b, DBKEY_LAYOUT);
  assert.ok(ma.shard >= 1 && ma.shard <= 5 && mb.shard >= 1 && mb.shard <= 5);
  if (distPrev) assert.ok(ma.counter > distPrev, "node-a counter advances");
  distPrev = ma.counter;
}
assert.equal(distA.leases().length, 1);
assert.ok(distA.leases()[0].dimension === "counter");
assert.ok(distA.hybridNow().physical_ms >= 1700000000000);

// init() resolves (engine already up in Node)
assert.equal(await init(), true);

// loosen proofs: truncation coerces with a warning, cap is gone from JS
let capErr = null;
try { genStructuredMany(DBKEY_LAYOUT, 1_000_001); } catch (e) { capErr = e; }
assert.ok(capErr instanceof Error && /too large/.test(capErr.message), "engine safety cap reports cleanly");console.log("wasm bridge smoke: all assertions passed");
