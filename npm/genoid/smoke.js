// Bridge smoke test: root API only, general names.
import assert from "node:assert/strict";
import {
  generateUuid,
  generateUuidV4,
  generateUuidV7,
  toUuidString,
  uuidToBytes,
  readStructuredFields,
  readStructuredFieldsBigInt,
  completeLayout,
  validateLayout,
  sampleLayout,
  sampleRelationalLayout,
  StructuredIdGenerator,
  RelationalIdGenerator,
  LocalCounterAllocator,
  DistributedGenerator,
  verifyRelationalId,
  verifyRelationalIdSealed,
  genRelationalSealed,
  validateRelationalLayout,
  seal,
  verify,
  mask,
  unmask,
  hmacSha256,
  layout,
  init,
  validate,
  version,
  NIL,
  MAX,
} from "./index.js";

const V8 = /^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
assert.match(generateUuid(), V8, "generateUuid v8");
assert.match(generateUuidV4(), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "v4");
assert.match(generateUuidV7(), /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "v7");

const id = generateUuid();
const bytes = uuidToBytes(id);
assert.equal(bytes.length, 16);
assert.equal(toUuidString(bytes), id, "round-trip");
assert.equal(validate(id), true);
assert.equal(version(id), 8);
assert.equal(validate("nope"), false);
assert.equal(NIL, "00000000-0000-0000-0000-000000000000");
assert.equal(MAX.length, 36);

const layout0 = sampleLayout();
assert.equal(validateLayout(layout0), true);
assert.notEqual(sampleLayout(), layout0, "sampleLayout returns a fresh copy");
const gen = new StructuredIdGenerator(layout0);
for (let i = 0; i < 200; i++) {
  const s = gen.nextId();
  assert.match(s, V8, "structured v8");
  const f = readStructuredFields(s, layout0);
  assert.ok(Number.isInteger(f.shard) && f.shard >= 1 && f.shard <= 5, "shard in 1..5");
  assert.ok(Number.isInteger(f.counter) && f.counter >= 0 && f.counter < 65536, "counter u16");
}
const stream = [gen.nextIdAt(1000), gen.nextIdAt(1000), gen.nextIdAt(1001)];
const counters = stream.map((s) => readStructuredFields(s, layout0).counter);
assert.equal(counters[1], counters[0] + 1, "counter advances within tick");
assert.equal(counters[2], counters[1] + 1, "counter advances across tick");
assert.equal(gen.nextIds(5).length, 5);
assert.equal(gen.nextIdsAt(2, 1002).length, 2);

const custom = completeLayout("custom", [
  { name: "tenant", start: 0, length: 12, type: "shard", constraint: { allowed: [1, 2, 3] } },
  { name: "seq", start: 66, length: 16, type: "counter", constraint: { monotonic: true } },
]);
const cgen = new StructuredIdGenerator(custom);
const cid = cgen.nextId();
assert.ok([1, 2, 3].includes(readStructuredFields(cid, custom).tenant), "tenant constraint holds");
const big = readStructuredFieldsBigInt(cid, custom);
assert.equal(typeof big.seq, "bigint");

const built = layout("built").timestamp("ts", 0, 48).shard("s", 52, 8, [1, 2]).counter("c", 66, 16).build();
assert.equal(validateLayout(built), true);

const relLayout = sampleRelationalLayout();
assert.equal(validateRelationalLayout(relLayout), true);
const rel = new RelationalIdGenerator(relLayout);
const rid = rel.nextId();
assert.match(rid, V8);
assert.equal(verifyRelationalId(rid, relLayout), true);
assert.equal(rel.nextIdsAt(2, 1000).length, 2);
const key = new Uint8Array(32).fill(7);
const sealedRel = genRelationalSealed(relLayout, key);
assert.equal(verifyRelationalIdSealed(sealedRel, relLayout, key), true);
assert.equal(verify(sealedRel, relLayout, key), false, "base verify does not accept a relation-bound tag");

const secureLayout = completeLayout("secure", [
  { name: "secret", start: 0, length: 32, type: "encrypted" },
  { name: "tag", start: 66, length: 32, type: "mac" },
]);
const secureId = new StructuredIdGenerator(secureLayout).nextId();
const masked = mask(secureId, secureLayout, key);
assert.equal(unmask(masked, secureLayout, key), secureId);
const sealed = seal(secureId, secureLayout, key);
assert.equal(verify(sealed, secureLayout, key), true);
assert.equal(hmacSha256("abc", key).length, 32);

const alloc = new LocalCounterAllocator(layout0);
const dist = new DistributedGenerator(layout0, "smoke-node", alloc, 4, 10_000);
assert.match(dist.nextIdAt(1_700_000_000_000), V8);
assert.equal(dist.leases().length, 1);
assert.notEqual(dist.leases()[0], null);
assert.equal(typeof dist.hybridNow().physical_ms, "number");

assert.throws(() => readStructuredFields("not-a-uuid", layout0), /./, "bad uuid rejected");
assert.throws(() => gen.nextIds(2.5), /integer in \[0, 1000000\]/, "bad batch size");
assert.throws(() => gen.nextIds(-1), /integer in \[0, 1000000\]/, "negative batch size");
assert.equal(await init(), true);

console.log("bridge smoke: all assertions passed");