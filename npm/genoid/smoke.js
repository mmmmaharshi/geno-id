'use strict';
// Bridge smoke test: exercises the npm wrapper (camelCase API + layout objects).
const assert = require("node:assert/strict");
const g = require("./index.js");

const V8 = /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
assert.match(g.genGenoID(), V8, "genGenoID v8");
assert.match(g.genV4Native(), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "v4");
assert.match(g.genV7(), /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "v7");
assert.match(g.genHashUUID(), /^[0-9a-f]{8}-[0-9a-f]{4}-5[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "hash v5");
assert.match(g.genMathRandom(), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "mr v4");

const id = g.genGenoID();
const bytes = g.uuidToBytes(id);
assert.equal(bytes.length, 16);
assert.equal(g.toUuidString(bytes), id, "round-trip");

for (let i = 0; i < 200; i++) {
  const s = g.genStructuredGenoID(g.DBKEY_LAYOUT);
  assert.match(s, V8, "structured v8");
  const f = g.readStructured(s, g.DBKEY_LAYOUT);
  assert.ok(f.shard >= 1 && f.shard <= 5, "shard in 1..5, got " + f.shard);
  assert.ok(Number.isInteger(f.counter) && f.counter >= 0 && f.counter < 65536, "counter u16");
}
const t = g.genStructuredGenoID(g.MULTITENANT_LAYOUT);
const tf = g.readStructured(t, g.MULTITENANT_LAYOUT);
assert.ok(tf.tenant >= 1 && tf.tenant <= 8, "tenant range");

const emptyId = g.genStructuredGenoID({ name: "empty", fields: [] });
assert.match(emptyId, V8, "empty layout is a valid v8 uuid");
assert.throws(() => g.readStructured("not-a-uuid", g.DBKEY_LAYOUT), /./, "bad uuid rejected");

console.log("bridge smoke: all assertions passed");
