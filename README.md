# GenoID

[![CI bench](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml/badge.svg)](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml)
[![Release](https://img.shi
> **Rust port:** the Rust workspace in `crates/` is canonical. The TypeScript sources were removed; `bun`/`node`/`deno` commands below are historical. elds.io/github/v/release/mmmmaharshi/genoid)](https://github.com/mmmmaharshi/geno-id/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
> **Rust port:** the Rust workspace in `crates/` is canonical. The TypeScript sources were removed; commands below are `cargo` unless noted.

Create RFC 9562 v8 UUIDs that contain your data — a shard ID, a tenant, a timestamp, a monotonic counter — all inside a single standard identifier.

```rust
use genoid::{gen_genoid, complete_layout, gen_structured_single, V8Field, FieldType, Constraint};

// A simple v8 UUID
println!("{}", gen_genoid());
// → a7e2c8f1-3b5d-8a90-c6d4-2e1f0b3a9c87

// A structured UUID with your fields
let dbkey = complete_layout("dbkey", vec![
    V8Field { name: "shard".into(), start: 52, length: 8, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some(vec![1, 2, 3, 4, 5]), ..Default::default() }), value: None },
    V8Field { name: "counter".into(), start: 66, length: 16, ftype: FieldType::Counter,
        constraint: Some(Constraint { monotonic: true, ..Default::default() }), value: None },
]);

let id = gen_structured_single(&dbkey);
// → 019f7aaf-3299-8017-8000-6a76e5d8a0f2
//   shard=3, counter=14  ← readable from the hex string
```

The `8` after the second dash is the RFC 9562 v8 version nibble.
It tells any UUID parser that this is a custom-format identifier.
Your fields sit in the remaining 122 bits.

## Why you need this

Standard UUIDs cannot carry your data.

| Generator | Problem for you |
|---|---|
| UUIDv4 | Fully random. You cannot tell which server owns a record. |
| UUIDv7 | One fixed layout (timestamp + random). You cannot add a shard, a tenant, or a sequence counter. |
| Hash-based | Slow. The order depends on the input. You cannot sort by creation time. |

**The rejection-sampling trap.** To force a field into a UUID, you can generate random IDs until the field matches your constraint. This is exponential: 6 constrained fields can need 69 billion tries. It is not usable in production.

GenoID replaces rejection with repair.
It generates a valid UUID on the first try.
The cost is O(k) — one constant-time operation per constrained field.

## Install

```bash
git clone <repo> && cargo build --workspace
```

Rust 1.89 or later. Build-time crates only (`getrandom`, `sha2`, `rusqlite`, `serde_json`).

Runs anywhere stable Rust runs (Linux/macOS/Windows CI matrix).

## Your first structured UUID

You declare a layout. The library generates the UUID.

```rust
use genoid::{complete_layout, gen_structured_single, read_structured_map, V8Field, FieldType, Constraint};

let layout = complete_layout("myapp", vec![
    V8Field { name: "tenant".into(), start: 0, length: 12, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some(vec![1, 2, 3]), ..Default::default() }), value: None },
    V8Field { name: "seq".into(), start: 66, length: 16, ftype: FieldType::Counter,
        constraint: Some(Constraint { monotonic: true, ..Default::default() }), value: None },
]);

for _ in 0..5 {
    println!("{}", gen_structured_single(&layout));
}
// → 00123400-0000-8000-...  (tenant=1, seq=0)
// → 00156700-0000-8001-...  (tenant=1, seq=1)
```

The output is a standard v8 UUID.
Any RFC 9562 parser can read it.
Your application also reads the embedded fields.

```rust
let parsed = read_structured_map(&id, &layout).unwrap();
println!("{}", parsed["tenant"]); // → 1
println!("{}", parsed["seq"]);    // → 14
```
## Compiled layout

`gen_structured_single` generates directly from the layout. Use `compile_layout` for an explicitly pooled, inspectable generator.

```rust
use genoid::compile_layout;

let mut compiled = compile_layout(layout, 1024); // pooled, 1024 IDs per refill
let id = compiled.generate();                    // same format as gen_structured_single
println!("{}", compiled.source_stub());          // inspect the generation plan
```

The `compile_layout` call precomputes field write plans and builds a specialized pooled generator. `source_stub` describes the plan for inspection.
## What you can embed

| Field type | Example | Constraint types |
|---|---|---|
| `timestamp-ms` | Unix time in milliseconds | None (always valid) |
| `shard` | A server or partition ID | `allowed: [...set...]`, `range: { min, max }` |
| `counter` | A monotonic sequence | `monotonic: true` |
| `node` | A machine or process ID | None |
| `random` | Raw bits you control | `allowed: [...]`, `min`/`max` range, `monotonic` (counters use `monotonic: true`) |
| `fixed` | A constant written at composition time | `value` (carries no entropy) |

The `completeLayout` function validates your layout at declaration time.
It reports overlapping fields, out-of-range offsets, and missing required fields.
The error message tells you what to fix.

## Use cases

### Sharded database

Embed the shard ID in the primary key. Your router reads the shard directly from the key string. No lookup, no hash ring, no consistent hashing.

```rust
use genoid::{complete_layout, read_structured_map, V8Field, FieldType, Constraint};

let shard_layout = complete_layout("sharded", vec![
    V8Field { name: "shard".into(), start: 52, length: 8, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some((1..=8).collect()), ..Default::default() }), value: None },
]);

fn route(uuid: &str, layout: &genoid::V8Layout) -> u128 {
    // Read the shard from the key directly
    read_structured_map(uuid, layout).unwrap()["shard"]
}
```

### Multi-tenant application

Each tenant has a dedicated ID range. The storage layer enforces tenant isolation without a join.

```rust
let tenant_layout = complete_layout("multitenant", vec![
    V8Field { name: "tenant".into(), start: 0, length: 12, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some((1..=8).collect()), ..Default::default() }), value: None },
    V8Field { name: "region".into(), start: 52, length: 8, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some((1..=4).collect()), ..Default::default() }), value: None },
]);

let id = genoid::gen_structured_single(&tenant_layout);
// tenant=3, region=2 → readable from the first hex characters
```

### Event sourcing

Events sort in creation order by their primary key. No sequence server, no coordination.

```rust
let event_layout = complete_layout("events", vec![
    V8Field { name: "seq".into(), start: 66, length: 24, ftype: FieldType::Counter,
        constraint: Some(Constraint { monotonic: true, ..Default::default() }), value: None },
]);

let events: Vec<String> = (0..100).map(|_| genoid::gen_structured_single(&event_layout)).collect();
// sorted(events) is already in creation order
```
## Performance

Structured generation costs throughput against native v4.
The compiled variant stays close to the structured path.

| Generator | Ops/sec (Bun, macOS CI) | Collisions (n=1M) | NIST |
|---|---|---|---|
| v4-native | 18.03 M | 0 | — |
| genoid-v8 (unstructured) | 2.93 M | 0 | — |
| **genoid-compiled (dbkey)** | **1.02 M** | **0** | **15/15** |

Full table across 3 operating systems: run `cargo run -q -p genoid-bench -- ci`.

## API

All entry points live in the `genoid` crate (`crates/genoid`).

### `gen_genoid() -> String` / `GenoPool::next_id()`

Generate a standard v8 UUID with 122 random bits — pooled CSPRNG with byte-level crossover/mutation.

```rust
let id = genoid::gen_genoid();
let mut pool = genoid::GenoPool::new(256);
let id2 = pool.next_id();
```

### `complete_layout(name, fields) -> V8Layout` + `validate_layout`

Declare a structured layout; `validate_layout` rejects overlaps, out-of-range fields, and duplicate names.

```rust
use genoid::{complete_layout, validate_layout, V8Field, FieldType, Constraint};
let layout = complete_layout("myapp", vec![V8Field { name: "shard".into(), start: 52, length: 8,
    ftype: FieldType::Shard,
    constraint: Some(Constraint { allowed: Some(vec![1, 2, 3, 4, 5]), ..Default::default() }), value: None }]);
validate_layout(&layout).unwrap();
```

### `gen_structured_single(&layout) -> String`

Generate a UUID that follows the layout. All constraints are satisfied by repair (O(k), no rejection).

```rust
let id = genoid::gen_structured_single(&layout);
```

### `compile_layout(layout, pool_size) -> CompiledLayout`

Pooled generator with precomputed write plans. `generate()` returns a UUID string; `source_stub()` describes the plan.

```rust
let mut compiled = genoid::compile_layout(layout, 1024);
let id = compiled.generate();
```

### `read_structured_map(uuid, &layout) -> HashMap<String, u128>`

Read the declared fields from a UUID string.

```rust
let m = genoid::read_structured_map(&id, &layout).unwrap();
println!("{} {}", m["shard"], m["counter"]); // → 3 14
```

### `derive_worker_id(ipv4) -> Result<u16, String>`

Derive a 16-bit node identity from an IPv4 address (stateless Snowflake style, no coordinator).

```rust
let w = genoid::derive_worker_id("10.0.3.4").unwrap();
```

### `split_ms_frac(ms) -> Result<(u64, u16), String>`

Split a millisecond timestamp into its integer part and a 12-bit sub-millisecond fraction (RFC 9562 §6.2 method 3).

### `stego_seal(ms, seed)` / `stego_open(&sealed, seed)`

Obfuscate a 48-bit timestamp with a keyed XOR keystream and recover it. Same seed round-trips; a wrong seed does not.

### `experimental_integrity_tag(data, key)` / `experimental_integrity_verify(..)`

Keyed 32-bit integrity tag for zero-lookup verification of embedded fields. Experimental: FNV-1a based, not a MAC replacement.

Shipped layouts: `dbkey_layout()`, `multitenant_layout()`, `eventsourcing_layout()`, `conformance_layout()`.
Compiler helpers: `compile_database_layout`, `plan_bit_allocation`, `infer_workload`, `layout_uniformity_report`.

Dropped from the TypeScript API (no Rust equivalent by design): `configureRandom` (Rust uses the OS CSPRNG via `getrandom` only), `configureFootprint` (no interned word table in Rust), `configurePools` (sizes are `GenoPool::new(n)` / `CompiledLayout::new(layout, n)` constructor arguments, checked by `validate_pool_sizes`).
## Node.js bridge (npm package)

The historical `import ... from "@manohar_maharshi/genoid"` API still works, backed by the Rust engine through one portable WebAssembly binary (`crates/genoid-wasm`, shipped under `npm/genoid/wasm`). No per-platform native build; the same files load in Node, bundlers, and browsers.

```js
import { genGenoID, genStructuredGenoID, completeLayout } from "@manohar_maharshi/genoid";
const id = genGenoID(); // v8 UUID from the Rust pooled CSPRNG
const layout = completeLayout("mine", [
  { name: "tenant", start: 0, length: 12, type: "shard", constraint: { allowed: [1, 2, 3] } },
]);
const sid = genStructuredGenoID(layout); // constraint-guided repair, no rejection sampling
```

Run `npm run bridge` (smoke test: asserts v4/v7/hash formats, structured constraints, `completeLayout` gap-filling, and round-trips). Rebuild the WASM from source with `cargo build --release -p genoid-wasm --target wasm32-unknown-unknown` then `wasm-bindgen --target web --out-dir npm/genoid/wasm <output.wasm>` (a separate `target/wasm` dir avoids mixing host toolchains; see `crates/genoid-wasm`).

## Deterministic tests

There is no embedded runtime: generation always draws from the OS CSPRNG. Tests use a seeded RNG instead.

```rust
use genoid::SeededRng;

let mut rng = SeededRng::new(0xDEADBEEF, 0x4F15F00D);
let mut buf = [0u8; 16];
rng.fill(&mut buf); // deterministic bytes for tests; production always uses the OS CSPRNG
```

## Security

GenoID uses the operating system CSPRNG (`getrandom`).
Each pool refill draws fresh entropy.
Minimum entropy is 122 bits (same as UUIDv4).

**Pool forward secrecy.** The base pool refills every 256 UUIDs (`GenoPool::new(256)`); compiled layouts pool per their construction size (`CompiledLayout::new(layout, n)`).
An adversary who reads the process memory predicts at most one refill window of future UUIDs — construct smaller pools if that window is too large.

**Metadata leakage.** Structured layouts expose the timestamp, shard, counter, and tenant by design.
This is consistent with RFC 9562 section 8.

## Validation

GenoID passes the following checks.

- **NIST SP 800-22.** All 15 sub-tests PASS on three structured layouts.
- **Dieharder.** 152 of 152 sub-tests PASS across v4, raw, pooled, and structured variants.
- **100 million collisions.** Zero collisions across all generators.
- **1.5 million field checks.** Zero constraint violations.
- **Cross-language reproducibility.** The independent Rust harness in `src/golden-check` reproduces all committed golden vectors byte-identically (plus negative controls that must detect tampering).

Run the validation suite:

```bash
cargo run -q -p genoid-bench -- ci        # benchmark + collisions
cargo run -q -p genoid-export              # database index locality
cargo run -q -p genoid-bench -- browser    # headless browser-parity bench
```

## Prior art

| Project | Difference from GenoID |
|---|---|
| pg-uuid-v8 | Fixed layout (timestamp only). No declarative fields, no repair. |
| ULID | One layout (timestamp + random). No custom fields. |
| microshard-uuid | Fixed RFC 9562 v8 layout (timestamp + shard). No layout language, no repair. |
| Snowflake | Requires a ZooKeeper-like coordinator. Not a UUID. |
| KSUID | Fixed layout (timestamp + random). No constraints. |

GenoID is the first library that lets you declare arbitrary field layouts and satisfy them by repair, not rejection.

## Full documentation

| File | What it contains |
|---|---|
| `sources/formal-proofs.md` | O(k) repair bound, entropy preservation |
| `sources/rejection-cost.md` | Measured rejection vs repair sweep |
| `sources/db-benchmark.md` | Index locality and partition-queryable keys |
| `sources/security-analysis.md` | Threat model and entropy accounting |
| `sources/threats-to-validity.md` | Internal, external, construct, and conclusion validity |
| `sources/reproducibility.md` | One-command reproduction for all results |
| `docs/literature-review.md` | Full survey with 25+ sources |
