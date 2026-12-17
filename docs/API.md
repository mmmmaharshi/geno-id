# GenoID API

Scope: the Rust library `genoid` and the npm/Wasm bridge `@manohar_maharshi/genoid`.
The Rust API is a layered facade: a small common surface hides the wider root export surface, and add-on modules disclose relational, security, distributed, and planner capabilities only when needed. The npm API is flat: every name is a root export. The Rust root keeps every earlier export; the npm entry renamed its exports to the general names below.

## Rust Frontier: `genoid::prelude`

Start with `use genoid::prelude::*;` — that is the common path. Pull an add-on module only when you need it.

### Layer 1 — common path (`genoid::prelude::*`)

| Frontier name | Export | Purpose |
|---|---|---|
| `Layout`, `Field` | `V8Layout`, `V8Field` | Layout types |
| `Constraint`, `FieldType` | same | Field constraint and type |
| `complete_layout` | same | Build a complete layout |
| `validate_layout` | same | Validate a layout |
| `sample_layout` | `dbkey_layout` | Sample layout (timestamp, shard, counter) |
| `read_structured_fields` | `read_structured_map` | Read declared fields |
| `StructuredIdGenerator` | `JointGenerator` | Stateful structured-ID stream (joint path) |
| `generate_uuid` | `gen_genoid` | Plain v8 UUID, no layout |
| `OsRng` | same | OS CSPRNG entropy source |

`StructuredIdGenerator` is stateful: counters advance across `next_id` /
`next_at` calls and the clock never moves backwards.

```rust
use genoid::prelude::*;

let layout = sample_layout();
let mut gen = StructuredIdGenerator::new(layout.clone(), OsRng).unwrap();
let id = gen.next_id();
let fields = read_structured_fields(&id, &layout).unwrap();
assert!((1..=5).contains(&fields["shard"]));

let plain = generate_uuid();
assert_eq!(plain.len(), 36);
```

### Layer 2 — add-on modules

| Module | Frontier names | Existing exports |
|---|---|---|
| `genoid::prelude::relational` | `Relation`, `RelationalLayout`, `RelationalIdGenerator`, `verify_relational_id`, `verify_relational_id_sealed` | `V8Relation`, `RelationalLayout`, new stateful generator, `verify_relational`, `verify_relational_sealed` |
| `genoid::prelude::security` | `seal`, `verify`, `mask`, `unmask` | same |
| `genoid::prelude::distributed` | `DistributedGenerator`, `LocalCounterAllocator`, `FileStore`, `Lease`, `HybridTimestamp` | `DistributedGenerator`, `InMemoryCounterAllocator`, `FileStore`, `Lease`, `HybridTimestamp` |
| `genoid::prelude::planner` | `plan_from_trace`, `FieldSpec`, `Role`, `Query`, `QueryKind`, `PlannedLayout` | same |

```rust
use genoid::prelude::*;
use genoid::prelude::relational::*;
use genoid::prelude::security::*;

let base = complete_layout("rel", vec![
    Field { name: "a".into(), start: 0, length: 4, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some(vec![1, 2, 3]), ..Default::default() }), value: None },
    Field { name: "b".into(), start: 4, length: 4, ftype: FieldType::Shard,
        constraint: Some(Constraint { allowed: Some(vec![4, 7, 9]), ..Default::default() }), value: None },
    Field { name: "tag".into(), start: 8, length: 32, ftype: FieldType::Mac, constraint: None, value: None },
]);
let rel = RelationalLayout::new(base, vec![Relation {
    name: "pair".into(), fields: vec!["a".into(), "b".into()],
    allowed: vec![vec![1, 4], vec![2, 7], vec![3, 9]],
}]).unwrap();
let key = [7u8; 32];
let mut gen = RelationalIdGenerator::new(rel, OsRng).unwrap();
let id = gen.next_id().unwrap();
verify_relational_id(&id, gen.layout()).unwrap();
let sealed = seal(&id, &gen.layout().base, &key).unwrap();
verify_relational_id_sealed(&sealed, gen.layout(), &key).unwrap();
```

```rust
use genoid::prelude::*;
use genoid::prelude::distributed::*;

let layout = sample_layout();
let store = FileStore::new("allocator.state");
let alloc = LocalCounterAllocator::new(&layout, store).unwrap();
let mut gen = DistributedGenerator::new(layout, "node-1", alloc, OsRng, 1024, 30_000).unwrap();
let id = gen.next_id_at(1_700_000_000_000).unwrap();
assert!(gen.lease().is_some());
```

```rust
use genoid::prelude::*;
use genoid::prelude::planner::*;

let planned = plan_from_trace(
    "tenant_heavy",
    vec![
        FieldSpec { name: "timestamp".into(), role: Role::Timestamp, cardinality: 0, width: None, weight: 0 },
        FieldSpec { name: "tenant".into(), role: Role::Lookup, cardinality: 8, width: None, weight: 0 },
        FieldSpec { name: "counter".into(), role: Role::Counter, cardinality: 0, width: None, weight: 0 },
    ],
    &[Query { field: "tenant".into(), count: 8_000, kind: QueryKind::Point }],
    2_000_000,
    0.01,
).unwrap();
assert_eq!(planned.report.order.first().map(String::as_str), Some("timestamp"));
```

## npm API (root exports)

Every name below is a root export of `@manohar_maharshi/genoid`. There is no namespace object.

### Core

| Export | Purpose |
|---|---|
| `generateUuid()` | Plain v8 UUID |
| `generateUuidV4()` | RFC 9562 v4 UUID |
| `generateUuidV7()` | RFC 9562 v7 UUID |
| `StructuredIdGenerator` | Stateful structured-ID stream (joint path) |
| `readStructuredFields(id, layout)` | Read declared fields |
| `readStructuredFieldsBigInt(id, layout)` | Exact BigInt reads |
| `completeLayout(name, fields)` | Build a complete layout |
| `validateLayout(layout)` | Validate a layout |
| `sampleLayout()` | Fresh sample layout (timestamp, shard, counter) |
| `layout(name)` | Layout builder |
| `init` | Initialize Wasm (required once in browsers) |
| `NIL`, `MAX` | Nil and max UUID strings |
| `validate(uuid)`, `version(uuid)` | Format check and version nibble |
| `toUuidString(bytes)`, `uuidToBytes(uuid)` | Byte codec |

### Structured compatibility

| Export | Purpose |
|---|---|
| `generateStructuredId(layout)` | One two-parent structured ID |
| `generateStructuredIds(layout, n)` | Batch on the two-parent path |

### Relational

| Export | Purpose |
|---|---|
| `RelationalIdGenerator` | Stateful relational-ID stream |
| `verifyRelationalId(id, layout)` | Check base fields and relations |
| `verifyRelationalIdSealed(id, layout, key)` | Check relations and keyed tag |
| `validateRelationalLayout(layout)` | Validate a relational layout |

### Integrity and concealment

`seal(id, layout, key)`, `verify(id, layout, key)`, `mask(id, layout, key)`, `unmask(id, layout, key)`, `hmacSha256(data, key)`.

### Distributed counters

`DistributedGenerator`, `LocalCounterAllocator` (in-memory per JS context).

### Methods on the stateful generators

`nextId()`, `nextIdAt(nowMs?)`, `nextIds(count)`, `nextIdsAt(count, nowMs?)`.

```js
import { StructuredIdGenerator, readStructuredFields, sampleLayout } from "@manohar_maharshi/genoid";

const layout = sampleLayout();
const gen = new StructuredIdGenerator(layout);
const id = gen.nextId();
const fields = readStructuredFields(id, layout);
console.log(fields.shard, fields.counter);
```

```js
import { DistributedGenerator, LocalCounterAllocator, sampleLayout } from "@manohar_maharshi/genoid";

const layout = sampleLayout();
const alloc = new LocalCounterAllocator(layout);
const dist = new DistributedGenerator(layout, "node-1", alloc, 16, 30_000);
const id = dist.nextIdAt(Date.now());
```
## Compatibility (full Rust root exports)

All of these remain exported from the crate root. Grouped by module:

**Structured layouts / generation**
`V8Layout`, `V8Field`, `Constraint`, `FieldType`, `DbkeySpec`, `complete_layout`, `dbkey_layout`,
`dbkey_layout_from`, `dbkey_fields`, `multitenant_layout`, `eventsourcing_layout`, `conformance_layout`,
`validate_layout`, `validate_id`, `allowed_ok`, `get_structured_generation_mode`, `get_field_value`,
`read_field_u64`, `write_field_value`, `copy_field`, `read_structured_map`, `stamp_version_variant`,
`force_version_variant`, `gen_structured_single`, `gen_structured_single_at`, `try_gen_structured_single_at`,
`gen_structured_many`, `gen_structured_many_at`, `gen_structured_many_seeded_at`, `gen_structured_joint_at`,
`repair_constraints`, `repair_constraints_entropy`, `compose_structured`, `compose_structured_compiled`,
`CompiledLayout`, `StructuredGenerator`, `JointGenerator`.

**Relational and keyed security**
`V8Relation`, `RelationalLayout`, `gen_relational_single`, `gen_relational_single_at`,
`try_gen_relational_single_at`, `gen_relational_sealed`, `gen_relational_sealed_at`,
`try_gen_relational_sealed_at`, `verify_relational`, `verify_relational_sealed`, `RelationalIdGenerator`,
`hmac_sha256`, `seal`, `verify`, `mask`, `unmask`.

**Entropy, UUID codec, baselines, legacy pool**
`Entropy`, `OsRng`, `SeededRng`, `bounded_u64`, `bounded_u128`, `to_uuid_string`, `try_to_uuid_string`,
`uuid_to_bytes`, `hex_val`, `STANDARD_FREE_MASK`, `gen_genoid`, `gen_v4_native`, `gen_v7`, `gen_v7_at`,
`gen_hash_uuid`, `gen_math_random`, `GenoPool`, `BufferedV8`, `mutate_child`, `scramble_byte`,
`GENO_ENTRY_BYTES`, `GENO_POOL_DEFAULT`, and `genoid::baselines::{gen_pg_uuid_v8, gen_pg_uuid_v8_at, gen_ulid_v8, gen_ulid_v8_at}`.

**Planner, compiler, registry**
`domain_size`, `required_residual`, `expected_cost`, `plan_layout`, `plan_layout_with_cost`,
`plan_from_trace`, `plan_from_trace_cost`, `Workload`, `FieldSpec`, `Role`, `Query`, `QueryKind`, `Trace`,
`TraceQuery`, `BitAllocationReport`, `PlannedLayout`, `CostModel`, `FillPlan`, `FillOp`, `FillStep`,
`Interpreter`, `FILL_PLAN_VERSION`, `generate_rust`, `layout_id`, `layout_id_hex`, `layout_signature`,
`verify_layout_signature`, `plan_migration`, `LayoutRegistry`, `PersistentLayoutRegistry`,
`MigrationStatus`, `FieldMap`, `MigrationPlan`.

**Distributed counters, stores, network**
`HybridTimestamp`, `HybridLogicalClock`, `Lease`, `CounterAllocator`, `AllocError`,
`InMemoryCounterAllocator`, `DistributedGenerator`, `DurableStore`, `MemoryStore`, `FileStore`,
`serve_counter_allocator`, `HttpCounterAllocator`.

## Compatibility (npm root exports)

The root entry now exposes the general names above. The two-parent helpers
remain as `generateStructuredId` / `generateStructuredIds`, and the layout
builder as `layout`. These earlier aliases were removed from the npm entry:
`genGenoID`, `genV4Native`, `genV7`, `genHashUUID`, `genMathRandom`,
`genStructuredGenoID`, `genStructuredMany`, `genJointGenoID`, `genJointMany`,
`readStructured`, `readStructuredBigInt`, `genRelationalGenoID`,
`genRelationalSealed`, `verifyRelationalGenoID`, `verifyRelationalSealed`,
`getStructuredGenerationMode`, the five `*_LAYOUT` constants, and the
`frontier` namespace. Their replacements are listed in the root tables above.
The Rust root keeps every earlier export.

## Notes

- Rust exposes the general names at the crate root and in `genoid::prelude`; the prelude also has `relational`, `security`, `distributed`, and `planner` submodules.
- `StructuredIdGenerator` / `RelationalIdGenerator` keep counter and clock state across calls. The one-shot helpers reseed counters per call; use the classes for streams.
- Rust `LocalCounterAllocator` + `FileStore` is durable. The JS `LocalCounterAllocator` is in-memory per JS context; use the `LeaseAllocator` interface for shared persistence.
- `plan_from_trace` overwrites `FieldSpec.weight` and `role` from the query trace; without a trace, build a layout directly with `complete_layout`.
- Rust is additive: no Rust export was removed, renamed, or signature-changed. The npm entry renamed its exports as listed above.