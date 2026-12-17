# GenoID

[![CI bench](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml/badge.svg)](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml)
[![Release](https://img.shields.io/github/v/release/mmmmaharshi/geno-id)](https://github.com/mmmmaharshi/geno-id/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

RFC 9562 v8 UUIDs that carry your data: shard, tenant, timestamp, monotonic counter. One standard identifier.

## Recommended API

General names, one path per job. Rust keeps the layered prelude; npm is flat.

- **Rust common path:** `use genoid::prelude::*;` (or the same names from the crate root).
- **Rust add-ons when needed:** `genoid::prelude::{relational, security, distributed, planner}`.
- **npm:** every name is a root export.
- **Full catalog:** [docs/API.md](docs/API.md).

### Rust

```rust
use genoid::prelude::*;

let layout = sample_layout();
let mut gen = StructuredIdGenerator::new(layout.clone(), OsRng).unwrap();
let id = gen.next_id();
let fields = read_structured_fields(&id, &layout).unwrap();
assert!((1..=5).contains(&fields["shard"]));
```

### JavaScript (Node, bundlers, browsers)

```js
import { StructuredIdGenerator, readStructuredFields, sampleLayout } from "@manohar_maharshi/genoid";

const layout = sampleLayout();
const gen = new StructuredIdGenerator(layout);
const id = gen.nextId();
const fields = readStructuredFields(id, layout);
```

Browsers and bundlers: `await init()` once after import. Node initializes synchronously.

### One path per job

| Job | Rust | JavaScript |
|---|---|---|
| Layout | `complete_layout`, `validate_layout` | `completeLayout`, `validateLayout` |
| Sample layout | `sample_layout` | `sampleLayout()` |
| Read fields | `read_structured_fields` | `readStructuredFields` |
| Structured IDs (stream) | `StructuredIdGenerator` | `StructuredIdGenerator` |
| Plain UUID | `generate_uuid` | `generateUuid` |
| Relational IDs (stream) | `prelude::relational::RelationalIdGenerator` | `RelationalIdGenerator` |
| Verify relational | `prelude::relational::verify_relational_id` (+ `_sealed`) | `verifyRelationalId` (+ `IdSealed`) |
| Integrity tag | `prelude::security::seal`, `verify` | `seal`, `verify` |
| Concealment | `prelude::security::mask`, `unmask` | `mask`, `unmask` |
| Distributed counters | `prelude::distributed::DistributedGenerator` + `LocalCounterAllocator` + `FileStore` | `DistributedGenerator` + `LocalCounterAllocator` |
| Workload planner | `prelude::planner::plan_from_trace` | — |

The generators are stateful: counters and the clock persist across calls. The two-parent helpers remain as `generateStructuredId` / `generateStructuredIds` (Rust: `gen_structured_single`, `StructuredGenerator`).
## What you can embed

| Field type | Example | Constraint |
|---|---|---|
| `timestamp-ms` | Unix milliseconds | none |
| `shard` | shard / tenant / region | allowed set, range |
| `counter` | monotonic sequence | `monotonic: true` |
| `node` / `process` | machine or worker identity | none |
| `random` | raw bits | allowed set, range |
| `fixed` | constant | `value` |
| `mac` / `encrypted` | keyed integrity / concealment | `seal`, `mask` |

`complete_layout` validates offsets, widths, overlaps, forced version/variant bits, and constraints at declaration time.

## Performance

The joint path draws one mixed-radix index over the constrained fields and one filler draw. On the shipped layouts it consumes **16 / 24 / 16 bytes per identifier** against **56 / 72 / 40** for the two-parent path, at **8.5 / 7.5 / 10.3M IDs/s** against **3.3 / 2.8 / 4.9M**.

- Exact by the free-component bijection: Lean checks the general k-field mixed-radix encode/decode roundtrip (229 theorems, `propext`/`Quot.sound` only).
- 16 golden streams / 16,000 UUIDs regenerate byte-for-byte in an independent Python implementation.
- Under a Zipfian 4096-tenant workload the planned order wins 12.6× on a matched probe and 7.4× on the hottest tenant.

## Verify

```sh
cargo run -q -p genoid-tool -- gates          # fmt, clippy, tests, paper, evidence, benchmarks, wasm bridge
cargo test -p genoid --test frontier_api      # Rust recommended surface, all five groups
node npm/genoid/bridge-smoke.mjs              # ESM and CJS bridge smoke
cargo doc -p genoid --no-deps                 # docs + prelude doctest source
```

## Install

Rust 1.89 or later. `cargo build --workspace` (about 40 s cold). Dependencies: `getrandom`, `sha2`, `rusqlite`, `serde_json`. Node uses the committed WebAssembly binary.

To rebuild the Wasm bridge:

```sh
cargo build --release -p genoid-wasm --target wasm32-unknown-unknown --target-dir target-wasm
wasm-bindgen --target web --out-dir npm/genoid/wasm target-wasm/wasm32-unknown-unknown/release/genoid_wasm.wasm
```

## Documentation

| File | Contents |
|---|---|
| [docs/API.md](docs/API.md) | Complete Rust and JS API catalog: Frontier + compatibility |
| [docs/spec/genoid-v8-layout.md](docs/spec/genoid-v8-layout.md) | Normative bit layout, validation, repair, joint mode |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Paper harnesses, database/browser experiments, calibration, security, validation |
| [paper/paper.tex](paper/paper.tex) | Manuscript |

No export was removed, renamed, or signature-changed. The Frontier is additive.