// Bridge smoke test: exercises the ESM wrapper (historical import names).
import assert from "node:assert/strict";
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
  readStructured,
  completeLayout,
  validateLayout,
  validate,
  version,
  NIL,
  MAX,
  DBKEY_LAYOUT,
  MULTITENANT_LAYOUT,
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
assert.throws(() => genStructuredMany(DBKEY_LAYOUT, 1_000_001), /integer 0..1000000/, "batch cap");

// error contract: everything invalid throws instanceof Error (no raw strings, no traps)
const errCases = [
  () => uuidToBytes("not-a-uuid"),
  () => toUuidString(new Uint8Array(15)),
  () => toUuidString(new Uint8Array(17)),
  () => toUuidString("0123456789abcdef"),
  () => readStructured(genGenoID(), { name: "bad", fields: [{ name: "s", start: 120, length: 16, type: "shard" }] }),
  () => completeLayout("oob", [{ name: "s", start: 120, length: 16, type: "shard" }]),
  () => completeLayout("overlap", [{ name: "a", start: 0, length: 16, type: "random" }, { name: "b", start: 8, length: 16, type: "random" }]),
  () => completeLayout("nibble", [{ name: "v", start: 48, length: 4, type: "fixed", value: 15 }]),
  () => genStructuredMany(DBKEY_LAYOUT, 2.5),
  () => genStructuredMany(DBKEY_LAYOUT, -1),
  () => genStructuredMany(DBKEY_LAYOUT, NaN),
];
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
console.log("wasm bridge smoke: all assertions passed");
