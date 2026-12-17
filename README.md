# GenoID

[![CI bench](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml/badge.svg)](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml)
[![Release](https://img.shields.io/github/v/release/mmmmaharshi/geno-id)](https://github.com/mmmmaharshi/geno-id/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

GenoID creates RFC 9562 version-8 UUIDs that carry your data: a shard, a tenant, a timestamp, or a monotonic counter. You declare a layout, and the generator fills it exactly, so every allowed value has the same probability. The same layout runs in Rust and in JavaScript through a WebAssembly (Wasm) bridge.

## Generate your first ID

Rust:

```rust
use genoid::*;

let layout = sample_layout();
let mut gen = StructuredIdGenerator::new(layout.clone(), OsRng).unwrap();
let id = gen.next_id();
let fields = read_structured_fields(&id, &layout).unwrap();
println!("{} {}", fields["shard"], fields["counter"]);
```

JavaScript:

```js
import { StructuredIdGenerator, readStructuredFields, sampleLayout } from "@manohar_maharshi/genoid";

const layout = sampleLayout();
const gen = new StructuredIdGenerator(layout);
const id = gen.nextId();
const fields = readStructuredFields(id, layout);
console.log(fields.shard, fields.counter);
```

Node initializes the engine when the package loads. Browsers and bundlers call `await init()` once after import.

## Install

Rust 1.89 or later:

```sh
cargo build --workspace
```

The first build takes about 40 seconds. Later builds take about 5 seconds. Node uses the committed WebAssembly binary, so no native build runs.

## API at a glance

Five entry points cover most work:

- `sample_layout()` / `sampleLayout()`: a ready layout with timestamp, shard, and counter.
- `complete_layout()` / `completeLayout()`: build your own layout.
- `StructuredIdGenerator`: one stateful stream. Counters and the clock persist across calls.
- `read_structured_fields()` / `readStructuredFields()`: read the fields back.
- `generate_uuid()` / `generateUuid()`: a plain v8 UUID with no layout.

The full catalog is in [docs/API.md](docs/API.md).

## What you can embed

| Kind | Field types |
|---|---|
| Time and order | `timestamp-ms`, `counter` |
| Identity and routing | `shard`, `node`, `process` |
| Raw and constant | `random`, `fixed` |
| Keyed protection | `mac` (integrity), `encrypted` (concealment) |

`complete_layout` checks offsets, widths, overlaps, the version and variant bits, and every constraint before you generate.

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

Next: run the example above, then open [docs/API.md](docs/API.md) for every export.
