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
const jbatch = g.genJointMany(g.DBKEY_LAYOUT, 50);
assert.equal(jbatch.length, 50);
assert.match(g.genJointGenoID(g.DBKEY_LAYOUT), V8, "cjs joint v8");
let threw = null;
try { g.uuidToBytes("nope"); } catch (e) { threw = e; }
assert.ok(threw instanceof Error, "cjs errors are Error instances");
assert.equal(g.validate(g.genGenoID()), true);
assert.equal(g.validate("nope"), false);
assert.equal(g.version(g.genV4Native()), 4);

// relational surface (CJS parity with the ESM smoke)
assert.equal(typeof g.genRelationalGenoID, "function");
assert.equal(typeof g.genRelationalSealed, "function");
const rel = g.genRelationalGenoID(g.RELATIONAL_LAYOUT);
assert.match(rel, V8);
assert.equal(g.verifyRelationalGenoID(rel, g.RELATIONAL_LAYOUT), true);
assert.equal(g.validateRelationalLayout(g.RELATIONAL_LAYOUT), true);
const relKey = new Uint8Array(32).fill(13);
const relSealed = g.genRelationalSealed(g.RELATIONAL_LAYOUT, relKey);
assert.equal(g.verifyRelationalSealed(relSealed, g.RELATIONAL_LAYOUT, relKey), true);

// secure + distributed surface (CJS parity with the ESM smoke)
assert.equal(typeof g.seal, "function");
assert.equal(typeof g.DistributedGenerator, "function");
const secureLayout = g.layout("secure").encrypted("tenant", 52, 12).mac("tag", 66, 32).build();
const secureKey = new Uint8Array(32).fill(3);
const sealed = g.seal(g.mask(g.genStructuredGenoID(secureLayout), secureLayout, secureKey), secureLayout, secureKey);
assert.equal(g.verify(sealed, secureLayout, secureKey), true);
const jsAlloc = {
  next: {}, seq: {}, leases: {},
  acquire(dimension, node_id, tick, now_ms, block_size, ttl_ms) {
    this.next[dimension] ??= 0; this.seq[dimension] = (this.seq[dimension] ?? 0) + 1;
    const start = this.next[dimension]; const end = start + block_size; this.next[dimension] = end;
    const lease = { epoch: this.seq[dimension], dimension, node_id, tick, start, end_exclusive: end, expires_at_ms: now_ms + ttl_ms };
    this.leases[dimension + ":" + node_id] = lease;
    return { ...lease };
  },
  renew(lease, now_ms, ttl_ms) {
    const cur = this.leases[lease.dimension + ":" + lease.node_id];
    if (!cur || cur.epoch !== lease.epoch) throw new Error("stale lease");
    cur.expires_at_ms = now_ms + ttl_ms;
    return { ...cur };
  },
  validate(lease, now_ms) {
    const cur = this.leases[lease.dimension + ":" + lease.node_id];
    return !!cur && cur.epoch === lease.epoch && now_ms < cur.expires_at_ms;
  },
  release(lease) { delete this.leases[lease.dimension + ":" + lease.node_id]; return true; },
};
const dist = new g.DistributedGenerator(g.DBKEY_LAYOUT, "cjs-node", jsAlloc, 4, 10000);
const distId = dist.nextIdAt(1700000000000);
assert.match(distId, V8);
assert.equal(g.version(distId), 8);
assert.equal(g.NIL, "00000000-0000-0000-0000-000000000000");

(async () => {
  const esm = await import("./index.js");
  for (const k of ["DBKEY_LAYOUT", "MULTITENANT_LAYOUT", "EVENTSOURCING_LAYOUT", "CONFORMANCE_LAYOUT", "RELATIONAL_LAYOUT"]) {
    assert.deepEqual(g[k], esm[k], `layout drift: ${k}`);
  }
  const fns = ["genGenoID","genV4Native","genV7","genHashUUID","genMathRandom","toUuidString","uuidToBytes","genStructuredGenoID","genStructuredMany","genJointGenoID","genJointMany","genRelationalGenoID","genRelationalSealed","verifyRelationalGenoID","verifyRelationalSealed","validateRelationalLayout","readStructured","completeLayout","validateLayout","getStructuredGenerationMode","validate","version"];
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
