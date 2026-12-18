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

Joint sampling draws one bounded index over the constrained fields and the filler space together from a persistent bit reservoir, then decodes both by mixed-radix divmod and bit scatter. The decode is a bijection, so the result is exact conditional on the fixed clock and counter state, and expected random bits stay within two of the domain entropy.

- Bytes per ID: 6.7, 13.4, and 12.3 against 55.7, 71.7, and 40.0 for two-parent composition (dbkey, multitenant, eventsourcing).
- Throughput: 9.6, 8.8, and 10.0 million IDs per second against 3.5, 2.8, and 5.1 million.
- Workload planning: under a Zipfian 4096-tenant trace, the planned order wins 12.6 times on a matched probe and 7.4 times on the hottest tenant.

- Structured single-ID generation executes 1.38x fewer instructions than at `6aa5533`; interleaved release runs measured a 1.21x median throughput gain (see `results/structured-release-compare.json`).
- One-shot joint sampling: 4.57M IDs/s after caching the joint plan, up from 0.54M (8.5x), with identical output; precomputed state-field ops and 64-bit mixed-radix divmod cut a further ~1.18x against the repair path.
- npm Wasm export: 316,156 bytes after the `wasm-release` profile (opt-level z, fat LTO, panic abort) plus `wasm-opt -Oz`, down from 639,822 bytes (2.2x smaller).

Lean checks the general mixed-radix roundtrip and bit-reservoir invariants (232 theorems, only `propext` and `Quot.sound`). Sixteen golden streams (16,000 UUIDs) regenerate byte for byte in an independent Python implementation.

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
| [docs/security/threat-model.md](docs/security/threat-model.md) | Keyed-path threat model, self-review findings, audit scope |
| [paper/paper.tex](paper/paper.tex) | Manuscript |
