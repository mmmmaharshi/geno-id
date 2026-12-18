'use strict';
// CJS smoke: same root API as ESM, synchronous require.
const assert = require("node:assert/strict");
const g = require("./index.cjs");

const V8 = /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
assert.match(g.generateUuid(), V8, "cjs generateUuid");
assert.match(g.generateUuidV4(), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "cjs v4");
assert.match(g.generateUuidV7(), /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "cjs v7");

const layout = g.sampleLayout();
assert.equal(g.validateLayout(layout), true);
const gen = new g.StructuredIdGenerator(layout);
const batch = gen.nextIds(50);
assert.equal(batch.length, 50);
assert.match(batch[0], V8);
assert.equal(gen.nextIdsAt(2, 1000).length, 2);
assert.throws(() => gen.nextIds(2.5), /integer in \[0, 1000000\]/);

const id = batch[0];
const fields = g.readStructuredFields(id, layout);
assert.ok(fields.shard >= 1 && fields.shard <= 5);
assert.equal(typeof g.readStructuredFieldsBigInt(id, layout).counter, "bigint");

const relLayout = g.sampleRelationalLayout();
const rel = new g.RelationalIdGenerator(relLayout);
const rid = rel.nextId();
assert.equal(g.verifyRelationalId(rid, relLayout), true);
const key = new Uint8Array(32).fill(13);
const sealed = g.genRelationalSealed(relLayout, key);
assert.equal(g.verifyRelationalIdSealed(sealed, relLayout, key), true);
assert.equal(g.verify(sealed, relLayout, key), false);

const alloc = new g.LocalCounterAllocator(layout);
const dist = new g.DistributedGenerator(layout, "cjs-node", alloc, 4, 10000);
assert.match(dist.nextIdAt(1700000000000), V8);
assert.equal(dist.leases().length, 1);

assert.equal(g.validate(g.generateUuid()), true);
assert.equal(g.validate("nope"), false);
assert.equal(g.version(g.generateUuidV4()), 4);
assert.equal(g.NIL, "00000000-0000-0000-0000-000000000000");

let threw = null;
try { g.uuidToBytes("nope"); } catch (e) { threw = e; }
assert.ok(threw instanceof Error, "cjs errors are Error instances");

(async () => {
  const esm = await import("./index.js");
  for (const k of ["sampleLayout", "sampleRelationalLayout"]) {
    assert.deepEqual(g[k](), esm[k](), `layout drift: ${k}`);
  }
  const fns = ["generateUuid","generateUuidV4","generateUuidV7","toUuidString","uuidToBytes","readStructuredFields","readStructuredFieldsBigInt","completeLayout","validateLayout","sampleLayout","sampleRelationalLayout","verifyRelationalId","verifyRelationalIdSealed","validateRelationalLayout","seal","verify","mask","unmask","hmacSha256","layout","validate","version","init"];
  for (const f of fns) assert.equal(typeof g[f], "function", `cjs missing ${f}`);
  for (const k of ["StructuredIdGenerator","RelationalIdGenerator","LocalCounterAllocator","DistributedGenerator"]) assert.equal(typeof g[k], "function", `cjs missing class ${k}`);
  const a = g.layout("t").timestamp("ts", 0, 48).shard("s", 52, 8, [1, 2]).build();
  const b = esm.layout("t").timestamp("ts", 0, 48).shard("s", 52, 8, [1, 2]).build();
  assert.deepEqual(a, b);
  assert.equal(await g.init(), true);
  console.log("cjs bridge smoke: all assertions passed");
})().catch((e) => { console.error(e); process.exit(1); });