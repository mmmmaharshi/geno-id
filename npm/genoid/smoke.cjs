'use strict';
// CJS entry smoke: same API, same layouts, sync require (no top-level await).
const assert = require("node:assert/strict");
const g = require("./index.cjs");

const V8 = /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
assert.match(g.genGenoID(), V8, "cjs genGenoID");
assert.match(g.genV4Native(), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "cjs v4");
const batch = g.genStructuredMany(g.DBKEY_LAYOUT, 50);
assert.equal(batch.length, 50);
assert.match(batch[0], V8);
let threw = null;
try { g.uuidToBytes("nope"); } catch (e) { threw = e; }
assert.ok(threw instanceof Error, "cjs errors are Error instances");
assert.equal(g.validate(g.genGenoID()), true);
assert.equal(g.validate("nope"), false);
assert.equal(g.version(g.genV4Native()), 4);
assert.equal(g.NIL, "00000000-0000-0000-0000-000000000000");

(async () => {
  const esm = await import("./index.js");
  for (const k of ["DBKEY_LAYOUT", "MULTITENANT_LAYOUT", "EVENTSOURCING_LAYOUT", "CONFORMANCE_LAYOUT"]) {
    assert.deepEqual(g[k], esm[k], `layout drift: ${k}`);
  }
  const fns = ["genGenoID","genV4Native","genV7","genHashUUID","genMathRandom","toUuidString","uuidToBytes","genStructuredGenoID","genStructuredMany","readStructured","completeLayout","validateLayout","getStructuredGenerationMode","validate","version"];
  for (const f of fns) assert.equal(typeof g[f], "function", `cjs missing ${f}`);
  // parity: CJS builder matches ESM builder output
  const esm2 = await import("./index.js");
  const a = g.layout("t").timestamp("ts", 0, 48).shard("s", 52, 8, [1, 2]).build();
  const b = esm2.layout("t").timestamp("ts", 0, 48).shard("s", 52, 8, [1, 2]).build();
  assert.deepEqual(a, b);
  const big = g.readStructuredBigInt(g.genStructuredGenoID(g.DBKEY_LAYOUT), g.DBKEY_LAYOUT);
  assert.equal(typeof big.shard, "bigint");
  assert.equal(await g.init(), true);
  console.log("cjs bridge smoke: all assertions passed");
})().catch((e) => { console.error(e); process.exit(1); });
