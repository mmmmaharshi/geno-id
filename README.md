# GenoID

[![CI bench](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml/badge.svg)](https://github.com/mmmmaharshi/geno-id/actions/workflows/bench.yml)
[![Release](https://img.shields.io/github/v/release/mmmmaharshi/geno-id)](https://github.com/mmmmaharshi/geno-id/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

Create RFC 9562 v8 UUIDs that contain your data: a shard ID, a tenant, a timestamp, a monotonic counter. All fit inside one standard identifier.

## Reproduce the paper

The manuscript's evidence is produced by this Rust workspace. Full-size commands and the artifact-to-claim map are in `results/artifact-manifest.json`; `python3 scripts/verify-paper-harnesses.py` runs every harness at reduced size and is the CI gate.

```sh
cargo run -q --release -p genoid-export -- --paper-harness=composite --rows=100000 --trials=10 --lookups=100
cargo run -q --release -p genoid-export -- --paper-harness=workload --rows=200000 --trials=5 --lookups=500
cargo run -q --release -p genoid-export -- --paper-harness=workload-sweep --rows=200000 --trials=5 --lookups=500
cargo run -q --release -p genoid-export -- --paper-harness=workload-scale --rows=50000,100000,200000,500000,1000000 --trials=3 --lookups=200
cargo run -q --release -p genoid-export -- --paper-harness=workload-tenant4096 --rows=200000 --trials=3 --lookups=200
cargo run -q --release -p genoid-export -- --paper-harness=workload-zipf --rows=200000 --trials=5 --lookups=500 --exponent=1.0
cargo run -q --release -p genoid-export -- --paper-harness=joint --rows=200000 --trials=5
cargo run -q --release -p genoid-export -- --paper-harness=ablation --rows=500000
cargo run -q --release -p genoid-export -- --paper-harness=microshard --rows=200000 --trials=5 --lookups=500 --burst=2000000
cargo run -q --release -p genoid-export -- --paper-harness=direct --rows=20000
cargo run -q --release -p genoid-export -- --paper-harness=cluster --rows=100000 --trials=5 --probes=200 --migrate=20000
cargo run -q --release -p genoid-bench -- e1 500000
```

The embedded-PostgreSQL arm runs `node scripts/pg-workload.mjs` after exporting IDs with `--export-ids`; the statistical suites are recorded in `results/statistics/rust-batteries.md`.

## Node.js bridge (npm package)

Import the package. The Rust engine powers the `import ... from "@manohar_maharshi/genoid"` API through one portable WebAssembly binary (`crates/genoid-wasm`, shipped under `npm/genoid/wasm`). There is no per-platform native build. The same files load in Node, bundlers, and browsers.

```js
import { genGenoID, genStructuredGenoID, completeLayout } from "@manohar_maharshi/genoid";
const id = genGenoID(); // v8 UUID from a direct 16-byte OS CSPRNG draw
const layout = completeLayout("mine", [
  { name: "tenant", start: 0, length: 12, type: "shard", constraint: { allowed: [1, 2, 3] } },
]);
const sid = genStructuredGenoID(layout); // constraint-guided repair, no rejection sampling
```

Cross-field relations are a separate call. Overlapping relations are sampled exactly from the joint admissible set:

```js
import { genRelationalGenoID, verifyRelationalGenoID, genRelationalSealed, RELATIONAL_LAYOUT } from "@manohar_maharshi/genoid";
const rid = genRelationalGenoID(RELATIONAL_LAYOUT);
verifyRelationalGenoID(rid, RELATIONAL_LAYOUT); // true
const sealed = genRelationalSealed(RELATIONAL_LAYOUT, new Uint8Array(32).fill(7));
```

The entropy-optimal joint path is exposed through the same wasm binary:

```js
import { genJointGenoID, genJointMany } from "@manohar_maharshi/genoid";
const jid = genJointGenoID(layout);      // one mixed-radix index + one filler draw
const jbatch = genJointMany(layout, 1000); // same path, no per-call boundary crossing
```

It is exact by the same free-component bijection and consumes 16--24 bytes per identifier against 40--72 for the two-parent path.

Run `npm run bridge` to run the ESM and CJS smoke tests (formats, constraints, gap-filling, counters, joint sampling, overlapping relations, sealed integrity, error contract, round-trips).

To rebuild the WASM from source:

1. Run `cargo build --release -p genoid-wasm --target wasm32-unknown-unknown`.
2. Then run `wasm-bindgen --target web --out-dir npm/genoid/wasm <output.wasm>`.

A separate `target/wasm` dir keeps host toolchains apart.

```js
import { validate, version, validateLayout, readStructuredBigInt, layout, init } from "@manohar_maharshi/genoid";
await init(); // no-op in Node (sync init), required once in browsers before first call
validate(id); // boolean, never throws
validateLayout(myLayout); // boolean: bounds, overlaps, forced-bit reservation
version(id); // 4 | 5 | 7 | 8
readStructuredBigInt(id, layout); // exact BigInt values (numbers lose precision past 2^53)
const l = layout("mine").shard("tenant", 0, 12, [1, 2, 3]).counter("seq", 66, 24).build();
```

Node loads `index.js` synchronously, with no top-level await. Browsers and bundlers resolve `index.browser.js`. `require()` gets `index.cjs` with sync init.

The library rejects declared fields that cover the forced version (bits 48-51) or variant (bits 64-65) nibbles. `validateLayout` returns false instead of silently corrupting reads.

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
This nibble tells any UUID parser that this is a custom-format identifier.
Your fields sit in the remaining 122 bits.

## Install

To build from source:

1. Clone the repo: `git clone <repo>`.
2. Build the workspace: `cargo build --workspace`.

The first build takes about 40 seconds. Later builds take about 5 seconds. Use Rust 1.89 or later. The build needs only `getrandom`, `sha2`, `rusqlite`, and `serde_json`. It runs on Linux, macOS, and Windows.

## Your first structured UUID

You declare a layout. Then generate UUIDs from it.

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
## What you can embed

| Field type | Example | Constraint types |
|---|---|---|
| `timestamp-ms` | Unix time in milliseconds | None (always valid) |
| `shard` | A server or partition ID | `allowed: [...set...]`, `range: { min, max }` |
| `counter` | A monotonic sequence | `monotonic: true` |
| `node` | A machine or process ID | None |
| `random` | Raw bits you control | `allowed: [...]`, `min`/`max` range, `monotonic` (counters use `monotonic: true`) |
| `fixed` | A constant written at composition time | `value` (carries no entropy) |

The `complete_layout` function validates your layout at declaration time.
It reports overlapping fields, out-of-range offsets, and missing required fields.
The error message tells you what to fix.

## Performance

Structured generation costs throughput against a direct v8 draw: about 2.6M IDs/s against 17M on the same host, which is the price of composing typed, constrained fields rather than emitting random bits. The legacy GA pool sits in between at roughly 13M.

Run `cargo run -q -p genoid-bench --release -- showdown` for the native table on one host; the 3-OS by 3-engine browser matrix runs in CI.

`JointGenerator` draws one mixed-radix index over the constrained fields and one filler draw: 16 bytes per dbkey identifier (24 for multitenant) against 40-plus for the two-parent path, at 8.5M dbkey IDs/s against 3.3M. It is exact by the free-component bijection; `StructuredGenerator` remains the compatibility path.

## API

All entry points live in the `genoid` crate (`crates/genoid`).

### `gen_genoid() -> String`

Generate a standard v8 UUID with 122 random bits from a direct 16-byte OS CSPRNG draw.
The legacy `GenoPool` (a 34-byte-per-ID crossover/mutation buffer) remains for the ablation benchmark only; a plain buffered CSPRNG matches it and consumes half the bytes per ID.

```rust
let id = genoid::gen_genoid();

// Recommended high-throughput path: one OS fill per 256 IDs.
let mut buffered = genoid::BufferedV8::new(256);
let id2 = buffered.next_id();

// Legacy GA ablation, retained for the benchmark only.
let mut pool = genoid::GenoPool::new(256);
let id3 = pool.next_id();
```

### `complete_layout(name, fields) -> V8Layout` + `validate_layout`

Declare a structured layout. `validate_layout` rejects overlaps, out-of-range fields, duplicate names, empty names, zero-length fields, `min>max` ranges, valueless `fixed` fields, allowed/min/max values that do not fit the field width, empty allowed sets, `monotonic` on a non-counter field, counters without `monotonic`, timestamp constraints, and fields that cover the forced version/variant bits.

```rust
use genoid::{complete_layout, validate_layout, V8Field, FieldType, Constraint};
let layout = complete_layout("myapp", vec![V8Field { name: "shard".into(), start: 52, length: 8,
    ftype: FieldType::Shard,
    constraint: Some(Constraint { allowed: Some(vec![1, 2, 3, 4, 5]), ..Default::default() }), value: None }]);
validate_layout(&layout).unwrap();
```

### `gen_structured_single(&layout) -> String`

Generate a UUID that follows the layout. All constraints are satisfied by exact bounded draws: allowed sets draw uniformly from the set, ranges draw uniformly from `[min, max]`, and fixed fields are always written. Repair is O(k) with no rejection tail.

```rust
let id = genoid::gen_structured_single(&layout);
```

### `gen_structured_many(&layout, n) -> Vec<String>`

Generate a batch. Monotonic counters advance once per ID; on exhaustion they stall to the next millisecond and reset to 0 instead of wrapping. The `_at` variants (`gen_v7_at`, `gen_structured_single_at`, `gen_structured_many_at`) take an explicit millisecond clock for hosts without one.

```rust
let ids = genoid::gen_structured_many(&layout, 1000);
```

### `RelationalLayout`

Add cross-field relations to a layout. Disjoint relations draw each tuple independently; overlapping relations use exact recursive conditioning over the joint factor graph. `validate` rejects unknown fields, duplicate relation names, out-of-width or out-of-constraint tuple values, and contradictory relation sets.

```rust
use genoid::{complete_layout, gen_relational_single, verify_relational, Constraint, FieldType, RelationalLayout, V8Field, V8Relation};

let base = complete_layout("rel", vec![
    V8Field { name: "a".into(), start: 0, length: 4, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some((0..4).collect()), ..Default::default() }), value: None },
    V8Field { name: "b".into(), start: 4, length: 4, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some((0..4).collect()), ..Default::default() }), value: None },
]);
let layout = RelationalLayout::new(base, vec![V8Relation {
    name: "ab".into(), fields: vec!["a".into(), "b".into()],
    allowed: vec![vec![0, 0], vec![0, 1], vec![1, 0], vec![1, 2]],
}]).unwrap();
let id = gen_relational_single(&layout);
verify_relational(&id, &layout).unwrap();
```

`try_gen_relational_single_at` and `try_gen_relational_sealed_at` return errors instead of panicking; `gen_relational_sealed` writes the keyed integrity tag after the relations are sampled.

### `StructuredGenerator::next_id()`

Use this for a stream of keys. The clock never moves backwards (`max(now, last)`) and counters persist across calls, so the sequence stays monotonic.

```rust
use genoid::{dbkey_layout, OsRng, StructuredGenerator};

let mut gen = StructuredGenerator::new(dbkey_layout(), OsRng).unwrap();
let id = gen.next_id();
let fields = gen.read(&id).unwrap();
```

### `DistributedGenerator`

Generate unique, per-node monotonic IDs across processes. Counter blocks come
from a crash-safe allocator and expire under a fencing sequence; the hybrid
logical clock never moves backwards.

```rust
use genoid::{
    dbkey_layout, DistributedGenerator, InMemoryCounterAllocator, MemoryStore, OsRng,
};
use std::sync::Arc;

let layout = dbkey_layout();
let alloc = Arc::new(InMemoryCounterAllocator::new(&layout, MemoryStore::new()).unwrap());
let mut gen = DistributedGenerator::new(layout, "node-1", alloc, OsRng, 1024, 30_000).unwrap();
let id = gen.next_id_at(1_700_000_000_000)?;
```

### `HttpCounterAllocator`

Run the same allocator as an HTTP lease service for multi-process and
multi-host deployments:

```rust
use genoid::{HttpCounterAllocator, InMemoryCounterAllocator, FileStore, serve_counter_allocator};
use std::sync::{Arc, atomic::AtomicBool};
use std::net::TcpListener;

let alloc = Arc::new(
    InMemoryCounterAllocator::new(&layout, FileStore::new("alloc.bin")).unwrap(),
);
let listener = TcpListener::bind("127.0.0.1:0").unwrap();
let stop = Arc::new(AtomicBool::new(false));
std::thread::spawn(move || serve_counter_allocator(listener, alloc, stop));

let client = HttpCounterAllocator::new("http://127.0.0.1:8765").unwrap();
let mut gen = DistributedGenerator::new(layout, "node-1", client, OsRng, 1024, 30_000).unwrap();
```

Multi-host evidence: `scripts/multi-host-allocator-test.ps1` runs the allocator server (`alloc_server` bin, `FileStore` on a shared volume) and two independent client containers (`alloc_client` bins) on an isolated Podman network, SIGKILLs both clients mid-stream and restarts them, then SIGKILLs and restarts the server on the same store. Archived result (`results/multi-host-allocator.json`): 30,062 IDs across five segments, all unique, zero duplicates. The bash twin `scripts/multi-host-allocator-test.sh` runs the same topology on Linux and in CI (`bench.yml` multi-host job; archived `results/multi-host-allocator-linux.json`).

In JavaScript, the same generator runs over a synchronous host allocator object, and `seal`/`verify`/`mask`/`unmask`/`hmacSha256` are exported from all three entries (Node ESM, browser, CJS).

### `layout_id(&layout)` / `LayoutRegistry` / `plan_migration(old, new)`

Content-address a layout, register it with name-collision detection, and classify an old/new pair as `Identical`, `ReadCompatible`, or `Incompatible`.

```rust
use genoid::{layout_id_hex, plan_migration, LayoutRegistry, MigrationStatus, dbkey_layout};

let id = layout_id_hex(&dbkey_layout());
let mut reg = LayoutRegistry::new();
reg.register(dbkey_layout()).unwrap();
let plan = plan_migration(&dbkey_layout(), &dbkey_layout());
assert_eq!(plan.status, MigrationStatus::Identical);
```

### `PersistentLayoutRegistry`

Sign and persist registered layouts. Loading verifies every fingerprint and HMAC; any tampered byte fails the load.

```rust
use genoid::{dbkey_layout, FileStore, PersistentLayoutRegistry};

let reg = PersistentLayoutRegistry::new(FileStore::new("registry.bin"), [7u8; 32]).unwrap();
let id = reg.register(dbkey_layout()).unwrap();
assert!(reg.verify_all().is_ok());
```

### `plan_layout(&Workload)` / `FillPlan::compile` / `Interpreter`

Allocate a layout from field roles, cardinalities, and query weights, lower it
to a canonical fill plan, and run the reference interpreter.

```rust
use genoid::{plan_layout, FieldSpec, FillPlan, Interpreter, Role, SeededRng, Workload};

let planned = plan_layout("tenant_heavy", &Workload {
    fields: vec![
        FieldSpec { name: "timestamp".into(), role: Role::Timestamp, cardinality: 0, width: None, weight: 0 },
        FieldSpec { name: "tenant".into(), role: Role::Lookup, cardinality: 8, width: None, weight: 7987 },
        FieldSpec { name: "counter".into(), role: Role::Counter, cardinality: 0, width: None, weight: 0 },
    ],
    n_ids: 200_000,
    collision_tau: 0.01,
}).unwrap();
let plan = FillPlan::compile(&planned.layout).unwrap();
let mut interp = Interpreter::new(plan.clone(), SeededRng::new(1, 2));
let id = interp.next_id_at(1_700_000_000_000);
let mut compiled = genoid::CompiledFill::new(plan.clone(), SeededRng::new(1, 2));
assert_eq!(compiled.next_id_at(1_700_000_000_000), id);
let source = genoid::generate_rust(&plan);
```

### `seal` / `verify` / `mask` / `unmask`

Add a keyed integrity tag or encrypt declared fields. A layout declares one `mac` field (32 or 64 bits) and any number of `encrypted` fields.

```rust
use genoid::{seal, verify, mask, unmask};

let key = [7u8; 32];
let sealed = seal(&mask(&id, &layout, &key)?, &layout, &key)?;
assert!(verify(&sealed, &layout, &key)?);
```

### `validate_id(uuid, &layout) -> bool`

Check that a UUID is v8, has the RFC 9562 variant, and satisfies every declared fixed value and non-monotonic constraint. It never panics.

```rust
assert!(genoid::validate_id(&id, &layout));
```

### `read_structured_map(uuid, &layout) -> HashMap<String, u128>`

Read the declared fields from a UUID string.

```rust
let m = genoid::read_structured_map(&id, &layout).unwrap();
println!("{} {}", m["shard"], m["counter"]); // → 3 14
```

The crate includes these layouts: `dbkey_layout()`, `multitenant_layout()`, `eventsourcing_layout()`, `conformance_layout()`.

## Calibrated planner

Fit the measured field-position costs and write the before/after report:

```
cargo run -q -p genoid-export -- --cost-model=1
```

The report at `results/cost-model.json` contains the fitted coefficients, the SQLite/PostgreSQL source measurements, and the predicted cost of the Smith plan versus the cost-optimized plan.

Run the end-to-end SQLite benchmark of the two plans:

```
cargo run -q -p genoid-export -- --cost-bench=1 --rows=50000 --queries=200
```

Measured on this host: prefix workload Smith range 28.4 ms, calibrated 0.041 ms (684x); timestamp-pinned workload Smith 31.3 ms, calibrated 39.2 ms (0.80x). The predicted 1.16x for the pinned plan is not realized when both plans full-scan.

PostgreSQL position sweep:

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/pg-position-sweep.ps1 -Rows 100000
```

Writes `results/cost-model-pg.json`. Shard-first range 7.96 ms vs shard-at-52 585.5 ms; the 52-to-56 slope is ~1%.

The generated DDL also includes one expression index per declared field and expression statistics for bounded fields. `scripts/pg-planner-test.ps1 -Rows 50000` proves the planner uses the shard index with accurate selectivity on a live PostgreSQL 18 cluster.

## Browser matrix

Run the three-engine browser benchmark (Chromium, Firefox, WebKit via Playwright):

```
python scripts/browser-matrix.py
```

Writes `results/browser-matrix-local.json`. CI (`.github/workflows/bench.yml`) runs the same page on 3 OS x 3 engines; the consolidated artifact is `browser-nine-env`, archived here as `results/browser-nine-env.json`. All 9 cells validate 10,000 version-8 IDs with 0 collisions and no page errors. The browser entry had two duplicate declarations that the matrix caught and the fix removes.

## PostgreSQL

Generate a partitioned table, per-field extractors, checks, and 200 seeded rows:

```
cargo run -q -p genoid-export -- --pg-ddl=dbkey --pg-table=events --pg-partition=shard --pg-fixture=200 --pg-out=results/pg-extension.sql
```

Run the live test against a throwaway PostgreSQL 18 cluster:

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/pg-live-test.ps1
```

The test asserts row counts, `is_v8`, extractor values, and an `EXPLAIN` plan that scans only `events_p3`.

Build and load the optional native accelerator (same assertions):

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/pg-live-test.ps1 -Native
```

Loading the native library installs a planner hook (`genoid.enable_planner_rewrite`, default on) that rewrites prefix predicates `genoid.bits(id, 0, L) <cmp> V` into primary-key ranges (`id >= lo AND id < hi`), since MSB-first bit order matches UUID memcmp order. `scripts/pg-planner-hook-test.ps1 -Rows 50000` proves it on a live cluster: sequential scan with the rewrite off, PK index scan with it on, identical counts. CI (`bench.yml` native job) builds the extension with `make -C native` and runs the same test on Linux (`scripts/pg-planner-hook-test.sh`) in a `postgres:18` container.

## Deterministic tests

There is no embedded runtime. Generation always draws from the OS CSPRNG. Tests use a seeded RNG instead.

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

**Buffered-path forward secrecy.** `gen_genoid()` draws directly, so there is no pool to compromise. The legacy `GenoPool` refills every 256 UUIDs; an adversary who reads the process memory predicts at most one refill window. A plain buffered CSPRNG has the same exposure with a smaller buffer and no crossover layer, which is why it is the recommended high-throughput path.

**Metadata leakage.** Structured layouts expose the timestamp, shard, counter, and tenant by design.
This is consistent with RFC 9562 section 8.

## Validation

GenoID passes these checks:

- NIST SP 800-22: all 15 sub-tests PASS on three structured layouts.
- Dieharder: 152 of 152 sub-tests PASS across v4, raw, pooled, and structured variants.
- Collisions: zero collisions across all generators in the 100-million-draw check.
- Field checks: zero constraint violations in 1.5 million checks.
- Cross-language check: the independent Rust harness in `src/golden-check` reproduces all committed golden vectors byte-identically, plus negative controls that detect tampering.

Run the validation suite:

```bash
cargo run -q -p genoid-bench -- ci        # benchmark + collisions
cargo run -q -p genoid-export              # database index locality
cargo run -q -p genoid-bench -- browser    # Rust headless benchmark (browser matrix runs in CI)
```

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

Next: copy the `gen_genoid` example and generate your first ID.
