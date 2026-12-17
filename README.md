# GenoID

[![CI bench](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml/badge.svg)](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml)
[![Release](https://img.shields.io/github/v/release/mmmmaharshi/geno-id)](https://github.com/mmmmaharshi/geno-id/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

GenoID creates RFC 9562 version-8 UUIDs that carry your data: a shard, a tenant, a timestamp, or a monotonic counter. You declare a layout, and the generator fills it exactly, so every allowed value has the same probability. The same layout runs in Rust and in JavaScript through a WebAssembly (Wasm) bridge.

This page follows the states you pass through, from no layout to a distributed generator.

## State 1: no layout yet

You have nothing declared. Start from a sample layout or build your own.

```rust
let layout = sample_layout();
```

```js
const layout = sampleLayout();
```

For your own fields, call `complete_layout(name, fields)`. Each field has a name, a start bit, a length, a type, and an optional constraint.

## State 2: layout ready

You have a layout. Make sure that it is valid before you generate.

```rust
validate_layout(&layout).unwrap();
```

```js
validateLayout(layout); // boolean, never throws
```

Validation rejects overlaps, out-of-range fields, version or variant bit coverage, empty allowed sets, and counters without `monotonic`.

| Kind | Field types |
|---|---|
| Time and order | `timestamp-ms`, `counter` |
| Identity and routing | `shard`, `node`, `process` |
| Raw and constant | `random`, `fixed` |
| Keyed protection | `mac` (integrity), `encrypted` (concealment) |

## State 3: generating and reading

You have a valid layout. Create one generator per stream. It keeps the clock and the counters.

```rust
let mut gen = StructuredIdGenerator::new(layout.clone(), OsRng).unwrap();
let id = gen.next_id();
let fields = read_structured_fields(&id, &layout).unwrap();
```

```js
const gen = new StructuredIdGenerator(layout);
const id = gen.nextId();
const fields = readStructuredFields(id, layout);
```

`nextIds(n)` generates a batch. `nextIdAt(now)` and `nextIdsAt(n, now)` set the clock. The clock never moves backwards.

Node initializes the engine when the package loads. Browsers and bundlers call `await init()` once after import.

## State 4: protecting and relating

You have an ID that must be checked or hidden. `seal` adds a keyed integrity tag, and `mask` encrypts declared fields.

```js
const secure = completeLayout("secure", [
  { name: "secret", start: 0, length: 32, type: "encrypted" },
  { name: "tag", start: 66, length: 32, type: "mac" },
]);
const raw = new StructuredIdGenerator(secure).nextId();
const key = new Uint8Array(32).fill(7);
const sealed = seal(raw, secure, key);
verify(sealed, secure, key); // true
const hidden = mask(raw, secure, key);
unmask(hidden, secure, key) === raw; // true
```

You have fields that must agree across a row. Build a relational layout and use `RelationalIdGenerator`. It samples the relation exactly, and `verifyRelationalId` checks the result.

```js
const rel = new RelationalIdGenerator(sampleRelationalLayout());
const rid = rel.nextId();
verifyRelationalId(rid, sampleRelationalLayout()); // true
```

## State 5: scaling out

You have several nodes that generate from one layout. Use `DistributedGenerator` with `LocalCounterAllocator`.

```js
const alloc = new LocalCounterAllocator(layout);
const dist = new DistributedGenerator(layout, "node-1", alloc, 1024, 30_000);
const id2 = dist.nextIdAt(Date.now());
```

Rust uses the same types with `FileStore` when the allocator state must survive a restart.

## Install

Rust 1.89 or later:

```sh
cargo build --workspace
```

The first build takes about 40 seconds. Later builds take about 5 seconds. Node uses the committed WebAssembly binary, so no native build runs.

## Performance

The joint path draws one mixed-radix index over the constrained fields and one draw for the remaining bits. Both maps are bijections, so the result is exact.

- Bytes per ID: 16, 24, and 16 against 56, 72, and 40 for the two-parent path (dbkey, multitenant, eventsourcing).
- Throughput: 8.5, 7.5, and 10.3 million IDs per second against 3.3, 2.8, and 4.9 million.
- Workload planning: under a Zipfian 4096-tenant trace, the planned order wins 12.6 times on a matched probe and 7.4 times on the hottest tenant.

Lean checks the general mixed-radix roundtrip (229 theorems, only `propext` and `Quot.sound`). Sixteen golden streams (16,000 UUIDs) regenerate byte for byte in an independent Python implementation.

## Verify

1. Run the full gate: `cargo run -q -p genoid-tool -- gates`
2. Run the API test: `cargo test -p genoid --test frontier_api`
3. Run the bridge smoke test: `node npm/genoid/bridge-smoke.mjs`

The full gate checks formatting, lint, tests, the paper, evidence, benchmarks, and the Wasm bridge.

## Documentation

| File | Contents |
|---|---|
| [docs/API.md](docs/API.md) | Every Rust and npm export |
| [docs/spec/genoid-v8-layout.md](docs/spec/genoid-v8-layout.md) | Normative bit layout, validation, repair, joint mode |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Harnesses, database and browser experiments, security |
| [paper/paper.tex](paper/paper.tex) | Manuscript |

The npm package renamed its exports to general names. The Rust crate keeps every earlier export.

Next: run State 1, then State 3. You have an ID in about one minute.