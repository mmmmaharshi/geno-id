# GenoID v8 Layout Specification (normative)

Status: implementation specification, version 1.
Scope: the `genoid` crate's RFC 9562 v8 structured path.
This document is written so an independent implementation can reproduce the
shipped behaviour. Where this document and the code disagree, the code is a
bug and the conformance suite must fail.

## 1. Bit numbering

A UUID is 16 bytes. Bit 0 is the most significant bit of byte 0; bit 127 is
the least significant bit of byte 15. Field values are read and written
MSB-first.

Bits 48-51 are the version nibble and MUST be `8`.
Bits 64-65 are the variant bits and MUST be `10`.
No declared field may cover a forced bit.

## 2. Layout document

```json
{
  "name": "dbkey",
  "fields": [
    { "name": "timestamp", "start": 0,  "length": 48, "type": "timestamp-ms" },
    { "name": "shard",     "start": 52, "length": 8,  "type": "shard",
      "constraint": { "allowed": [1, 2, 3, 4, 5] } },
    { "name": "counter",   "start": 66, "length": 16, "type": "counter",
      "constraint": { "monotonic": true } }
  ]
}
```

A field has:

- `name`: non-empty, unique within the layout.
- `start`: bit offset, 0..127.
- `length`: bits, at least 1; `start + length <= 128`.
- `type`: one of `timestamp-ms`, `timestamp-us`, `counter`, `shard`,
  `node`, `process`, `fixed`, `random`.
- `constraint`: optional `{ allowed, min, max, monotonic }`.
- `value`: required for `fixed`.

Fields may not overlap. A layout has at most 64 fields.

## 3. Validation

A layout is valid only if all of the following hold:

1. Names are non-empty and unique.
2. `length >= 1` and `start + length <= 128`.
3. No declared field covers bits 48-51 or 64-65.
4. `counter`, `timestamp-ms`, and `timestamp-us` fields are at most 64 bits.
5. `min <= max`.
6. `min`, `max`, and every `allowed` value fit in `length` bits.
7. An `allowed` set is non-empty.
8. `allowed` values are inside `[min, max]` when those bounds are present.
9. `monotonic` is permitted only on a `counter` field.
10. A `counter` field must declare `monotonic: true`.
11. Timestamp fields carry no constraint.
12. A `fixed` field has a `value` that fits in `length` bits.
13. Constraints on fields wider than 64 bits are rejected.
14. A `fixed` field declares no `constraint`.
15. A `counter` field carries only `monotonic`; `allowed`, `min`, and `max` are rejected.

## 4. Exact bounded draw

The only primitive used to choose a value from a set or range is an exact
bounded draw.

### 4.1 u64 bound (Lemire)

For `n = 1`, return 0. For `n > 1`:

```text
x = next_u64()
m = x * n                  // 128-bit product
low = low 64 bits of m
if low < n:
    threshold = (-n) mod n
    while low < threshold:
        x = next_u64()
        m = x * n
        low = low 64 bits of m
return high 64 bits of m
```

This is exactly uniform over `[0, n)`: the rejection zone removes the
biased tail rather than reducing it.

### 4.2 u128 bound

For `n <= u64::MAX`, use the u64 bound. Otherwise, let `k` be the number
of bits needed for `n - 1`, draw a 128-bit value, mask it to `k` bits, and
reject values `>= n`. The result is exactly uniform.

The Lean model `lean/Genoid/Bounded.lean` proves the key property:
accepted words are in bijection with `{y < n} x {j < B/n}`, so every output
has exactly `B/n` accepted preimages. `crates/genoid/tests/lemire_vectors.rs`
pins the shared golden vectors and checks the interval on a dense sample.

### 4.3 Bit reservoir and exact draw

Joint and relational modes use a persistent 64-bit bit reservoir instead of
whole-word draws. The reservoir starts empty. Refill fetches one 8-byte word from the
entropy source, interpreted little-endian, and makes all 64 bits available.
Bits are consumed least-significant first. `take_bits(k)` refills only when
the reservoir is empty, takes `take = min(k, avail)` low bits as one chunk,
accumulates `x = (x << take) | chunk`, shifts the reservoir right by `take`
(clearing it when `take` is 64), and repeats until `k` bits are collected.
The reservoir persists across identifiers, so leftover bits carry forward.

For `n <= 1`, `uniform_below(n)` returns 0 and consumes no bits. When `n` is
a power of two it returns `take_bits(log2 n)`. Otherwise it is the Fast Dice
Roller:

```text
v = 1; c = 0
loop:
    if v < n:
        q = floor((n - 1) / v)
        if q >= 2:
            k = floor(log2 q)
            bits = take_bits(k)
            v = v << k
            c = (c << k) | bits
            continue
    v = v << 1
    c = (c << 1) | next_bit()
    if v >= n:
        if c < n:
            return c
        v = v - n
        c = c - n
```

`next_bit()` refills when empty and returns the next low bit. Rejection
subtracts `n` from both `v` and `c` instead of discarding the prefix, so the
result is exactly uniform over `[0, n)`.

## 5. Composition

A candidate 128-bit value is generated. Typed fields are written in this
order:

1. `timestamp-ms`: the current millisecond tick, masked to the field.
2. `timestamp-us`: `tick * 1000`, masked to the field.
3. `fixed`: its declared value.
4. `counter`: the current counter value.
5. All other fields keep their generated bytes.

Then constraints are repaired (section 6), the version and variant bits are
stamped, and the value is formatted as a lowercase hyphenated UUID.

### 5.1 Joint mode

The joint mode generates the same admissible set with one bounded draw over
the constrained fields and the filler together.

1. Classify fields. `fixed`, `timestamp-ms`, `timestamp-us`, and `counter`
   fields are written from state. A field with `allowed`, `min`, or `max`
   is constrained; a field with no constraint is filler. Monotonic fields
   are state, not constrained draws.
2. For constrained field `i`, let `n_i` be the number of admissible values
   (`allowed.len()`, or the range width). Let `P = prod n_i`.
3. Let `r` be the number of bits not covered by step 1 or by the forced bits,
   and let `N = P * 2^r`. Any valid layout has at most 122 non-forced bits,
   so `N <= 2^122` and the combined domain fits in 128 bits.
4. Draw `k` uniformly from `[0, N)` with the bit-reservoir draw of
   section 4.3. Set `j = k mod P` and `f = floor(k / P)`. In declaration
   order, set `idx_i = j mod n_i` and `j = j / n_i`; write `allowed[idx_i]`,
   or `lo + idx_i` for a range. Place the `r` bits of `f`, most significant
   first, into the uncovered bits in ascending bit order.
5. Stamp the version and variant bits and format the UUID.

The decode is a bijection from `[0, N)` onto the product of the field
domains and the filler space, so the output is uniform on the admissible set.
`JointGenerator` keeps one reservoir across the stream. Counters initialise
once with the u64 draw of section 4.1 before the first identifier; each
identifier then consumes one bit-reservoir draw over `N` (no bits when
`N = 1`). The reservoir refills 64 bits (8 bytes) only when empty, so draws
are not rounded up to whole words and leftover bits carry forward. For the
shipped layouts, `N` is `5 * 2^50` for `dbkey`, `2^107` for `multitenant`,
and `2^98` for `eventsourcing`. A draw consumes at least 53 bits and
averages 53.6 bits for `dbkey`, exactly 107 bits for `multitenant`, and
exactly 98 bits for `eventsourcing`. Across the 1,000-identifier golden streams the
total entropy consumption is 6,704 bytes for `dbkey`, 13,376 for
`multitenant`, and 12,264 for `eventsourcing`, including the 8-byte counter
initialisation draw. The two-parent chain still consumes 40 plus repair
draws. `JointGenerator` exposes the mode; `gen_structured_joint_at` is the
one-shot form. The browser bridge exposes the same mode as `genJointGenoID`
and `genJointMany`.
## 6. Repair

For each field in declaration order:

- `fixed`: write the declared value.
- `monotonic`: skip. The generator owns the value (section 7).
- A field with no constraint: skip.
- A field whose current value satisfies the constraint: keep it. Keeping is
  exact because the candidate is uniform and the admissible set is uniform.
- `allowed` set: draw an index uniformly from `[0, len)` and write that
  value.
- `min` and `max`: draw uniformly from `[min, max]` and write the result.
- `min` only: draw uniformly from `[min, 2^length - 1]`.
- `max` only: draw uniformly from `[0, max]`.

Repair performs one pass. It never rejects a whole candidate and has no
unbounded tail beyond the bounded draw's own rejection loop.

## 7. Counter and clock

### 7.1 Counter

A counter has `length` bits and a maximum `M = 2^length - 1` (or
`u64::MAX` for a 64-bit counter).

On first use, initialise each counter uniformly in `[0, M/2]`.
For each emitted ID:

1. If any counter is at `M`, increment the tick by one, reset every counter
   to 0, and stop.
2. Otherwise increment every counter by one, capped at `M`.

A counter therefore never wraps inside a tick. It stalls to the next tick and
restarts at 0, preserving `(tick, counter)` order.

### 7.2 Clock

`StructuredGenerator` keeps the last tick. On each call:

```text
tick = max(last_tick, now)
```

The clock never moves backwards. If a counter exhausts, the generator may use
`last_tick + 1`, even if the host clock has not advanced.

The one-shot `gen_structured_many_at(layout, n, now)` starts at `now` and
follows the same counter rule; it is not a persistent stream.

## 8. Reading

`read_structured_map(uuid, layout)` parses the UUID, validates the layout,
and returns each field as an unsigned integer, MSB-first. Reading is the exact
inverse of writing for every field that fits in 64 bits; wider fields use
u128.

`validate_id(uuid, layout)` returns true only when the text is a v8 UUID
with the RFC 9562 variant, every fixed field matches, and every non-monotonic
constraint holds. Monotonic fields are sequence state and are not checked.

## 9. Contracts

A layout declares, at most, these contracts:

- **Uniqueness**: probabilistic from the residual random bits, or exact from
  a monotonic counter within one generator. Concurrent writers need disjoint
  node/process coordinates, a lease allocator, or one writer per scope.
- **Ordering**: `(tick, counter)` is non-decreasing in a
  `StructuredGenerator` stream. Lexicographic UUID order is not guaranteed
  unless the layout places the ordering fields above all varying fields.
- **Extraction**: every declared field is readable without parsing the rest
  of the key.
- **Evolution**: layout IDs are content-addressed (section 10); the registry
  maps ID and name to a declaration, and the migration planner classifies
  old/new pairs.
- **Leakage**: timestamp, shard, tenant, and counter are visible by design.
  Embedded fields are claims, not capabilities; authorization must verify
  them against session state.

## 10. Layout identity and migration

The layout ID is the first 16 bytes of
`SHA-256("genoid-layout-v1\0" || canonical(layout))`; the hex form is
lowercase. `canonical(layout)` is byte-exact (all integers big-endian):

- layout name: `u32be(byte length)` then the UTF-8 bytes;
- `u32be(field count)`;
- per field, in declaration order:
  - name as above;
  - `u32be(start)`, `u32be(length)`;
  - `u8(type_tag)`: `timestamp-ms`=1, `timestamp-us`=2, `counter`=3,
    `shard`=4, `node`=5, `process`=6, `fixed`=7, `random`=8, `mac`=9,
    `encrypted`=10;
  - constraint: `u8(0)` when absent; otherwise `u8(1)` followed by
    allowed (`u8(0)` when absent, else `u8(1) || u32be(count)` then each
    value as `u64be`, in declaration order), min (`u8(0)`/`u8(1) || u64be`),
    max (same), and monotonic `u8(0 or 1)`;
  - fixed value: `u8(0)` when absent, else `u8(1) || u64be(value)`.

A present-but-empty constraint encodes differently from an absent one.
The shipped Rust constructors complete a declaration before use by
appending `rand_<start>` random fields over every uncovered gap (bits
48-51 and 64-65 always count as covered); `layout_id` hashes the
completed declaration exactly as stored.
The persistent registry's `encoded_layout` is exactly `canonical(layout)`
(the same bytes, without the domain prefix), so the HMAC below signs the
canonical declaration bytes. `crates/genoid/tests/layout_id_vectors.rs`
and the Python conformance implementation pin the shipped layouts' IDs
byte-for-byte against this encoding.

A registry maps ID to a declaration and name to an ID. Registering a different
declaration under an existing name is an error; registering the same
declaration twice is idempotent. This prevents the name-keyed state footgun:
two structurally different layouts cannot share a registry entry.

`PersistentLayoutRegistry` stores the same mapping durably. Each record is
`HMAC-SHA256(key, "genoid-registry-v1\0" || layout_id || encoded_layout)`
over the canonical declaration encoding, persisted through a
`DurableStore` before registration becomes visible. Loading revalidates
every layout, fingerprint, and signature: any tampered byte, wrong key, or
truncation is a load error, never a silent repair.

`plan_migration(old, new)` returns:

- `Identical` when the IDs match;
- `ReadCompatible` when every new field has an old source with the same
  offset, width, and type, the new constraint accepts every value the old
  constraint admitted, and fixed values are unchanged; removed fields are
  ignored;
- `Incompatible` otherwise, with a reason.

This is a read/mapping plan, not a key rewrite. A moved field is incompatible
because the old bits are at the wrong offset; a full rewrite requires a
database-side migration and is out of scope for v1.

## 11. Compiler IR and allocation

`FillPlan::compile(layout)` lowers a validated layout to an ordered list of
`FillStep`s. Each step carries the field and one operation: `entropy`,
`timestamp-ms`, `timestamp-us`, `counter{slot}`, `fixed`, or `bounded`.

The canonical text encoding is `genoid-fill-plan-v1`, the layout ID and
name, the residual bit count, then one line per step.
`FillPlan::fingerprint()` is SHA-256 of that text, truncated to 16 bytes.
Two plans with the same canonical bytes are the same plan.

`Interpreter::new(plan, entropy)` is the reference semantics: one 16-byte
entropy fill, typed fields written, bounded groups drawn jointly (one exact
draw per group, split by mixed-radix divmod), version and variant stamped.
Counters and the clock follow section 7. Groups are greedy over consecutive
bounded fields with domain product at most 2^32; an oversized domain stays a
singleton. `CompiledFill` executes the same operations from precomputed
group products and matches the interpreter byte-for-byte on a shared entropy
stream. `generate_rust(plan)` emits equivalent stateless Rust source; the
differential suite pins interpreter/compiled equality across layouts, seeds,
and tick jumps.

`plan_layout(name, workload)` allocates:

- timestamp width 48 (or explicit), counter width 16 (or explicit);
- partition/lookup width `ceil(log2 cardinality)` (an explicit width is a
  floor);
- timestamps pinned first, counters pinned last, the rest sorted by
  `weight / width` descending (Smith);
- forced bits skipped;
- residual `122 - sum(widths)` at least the conservative union bound
  `ceil(log2(n(n-1) / (2 tau)))`;
- gaps filled with entropy by `complete_layout`.

`plan_from_trace` sums query counts per field, sets range fields to
partition and point fields to lookup, then calls `plan_layout`. The
conservative union bound supersedes the ratio printed in the earlier manuscript.

## 12. Calibrated cost model

`CostModel` fits field-position costs from `results/db-sqlite-composite.json`:

- point at bit 52: 11.71 us, slope 0.62 us/bit;
- range at bit 52: 22.72 ms, slope 1.81 ms/bit;
- prefix range (shard first): 7.38 ms;
- selectivity scales the range cost around the measured 0.2 baseline.

PostgreSQL p50s are reported as a cross-check, not used in the fit, because
the engines have different absolute scales.

`TraceQuery { field, kind, count, selectivity }` is the planner input.
`plan_layout_with_cost` pins timestamps first and counters last, evaluates every
permutation of up to six middle fields, and returns the minimum expected cost.
`plan_from_trace_cost` derives weights and roles from the trace.

`results/cost-model.json` archives the fit and the before/after: the mixed
point/range trace moves from `[timestamp, point, range]` to
`[timestamp, range, point]`, 5278.5 to 4561.0 ms predicted (1.16x). The
tenant-heavy trace is unchanged at 31515.3 ms.

The end-to-end SQLite benchmark is `results/cost-model-bench.json`. On
50k rows and 200 queries:

- Smith (point first): point 10.6 us, range full scan 28.1 ms;
- calibrated (range first): point 10.0 us, range prefix index 0.042 ms.

Predicted 3.06x; measured 684x. The model under-predicts because the composite
prefix cost was measured at a 20% selectivity while the benchmark queries
select 1/256 of the rows.

The timestamp-pinned workload in the same artifact has no prefix field. Smith
measures 31.3 ms and calibrated 39.2 ms (0.80x): the predicted 1.16x is not
realized when both plans must full-scan. The cost model is a prefix-vs-scan
model, not a smooth bit-offset model.

PostgreSQL position sweep (`results/cost-model-pg.json`, 100k rows):

- shard first: point 11.9 us, range 7.96 ms;
- shard at 52: point 12.1 us, range 585.5 ms;
- shard at 56: point 11.4 us, range 592.3 ms.

Fit: point slope 0, range slope 1.71 ms/bit; the 52 to 56 difference is about
1%, while the prefix-vs-scan gap is about 73x. `fit_from_pg_sweep` consumes
these coefficients.

## 13. Integrity and encryption

A layout may declare one `mac` field (32 or 64 bits) and any number of
`encrypted` fields (1..64 bits). The generator fills both with entropy;
`seal`, `verify`, `mask`, and `unmask` operate on the stored bytes.

- `seal(id, layout, key)` zeroes the mac field, computes HMAC-SHA256 over
  `layout_id || bytes`, writes the first `mac.length` bits, and returns
  the v8 value.
- `verify` recomputes the tag over the whole stored identifier and compares
  in constant time; any changed bit fails.
- `mask` XORs every encrypted field with a keyed stream derived from
  `HMAC-SHA256(key, layout_id || field_name || block_index)`;
  `unmask` is the same operation. The mask is deterministic per layout and
  field, so it is partial concealment and leaks equality across identifiers.
- The MAC covers the bytes as stored. If both are used, seal the masked value:
  `seal(mask(id, ...), ...)`. Masking after sealing invalidates the tag.

The key is a caller-supplied 32 bytes; the layout ID domain-separates layouts.
The JS entries expose `seal`, `verify`, `mask`, `unmask`, and
`hmacSha256` with the same semantics.

## 14. PostgreSQL integration

The `genoid-export` crate emits SQL-only PostgreSQL objects:

- `genoid.bits(uuid, start_bit, len) -> numeric`: MSB-first extraction over
  `uuid_send`.
- `genoid.is_v8(uuid) -> boolean`: version 8 and RFC 9562 variant.
- `CREATE DOMAIN genoid.v8 AS uuid CHECK (genoid.is_v8(VALUE))`; tables use
  this domain for `id`, so v8 is type-enforced.
- `genoid.<layout>_<field>(uuid) -> numeric`: one immutable extractor per
  declared field.
- `pg_ddl(layout, table, partition_by)` emits the extension, table checks,
  and, when a shard field is named, `PARTITION BY LIST (<shard>(id))` plus
  one child per allowed value and an expression index.
- Planner objects follow the table: one expression index per declared field
  and expression statistics (`CREATE STATISTICS`) for every bounded field,
  so selectivity estimation sees the same expressions queries use. Run
  `ANALYZE` after loading. `scripts/pg-planner-test.ps1` proves the
  planner picks the generated index with accurate estimates on 50k rows.
- `pg_fixture(layout, table, n)` emits seeded inserts.

An optional native accelerator (`native/genoid_native.c`) replaces
`genoid.bits` and `genoid.is_v8` with C implementations.
`pg_native_sql()` emits the `CREATE OR REPLACE` statements; the library is
resolved through `dynamic_library_path`. Build it with `native/build.ps1`
(Windows/MSVC) or `make -C native` (Unix), and exercise it live with
`scripts/pg-live-test.ps1 -Native`. Loading the library also installs a
planner hook (`genoid.enable_planner_rewrite`, default on) that rewrites
prefix predicates `genoid.bits(id, 0, L) <cmp> V` into primary-key ranges
(`id >= lo AND id < hi`), because MSB-first bit order matches UUID memcmp
order. `scripts/pg-planner-hook-test.ps1` proves it live on 50k rows:
sequential scan with the rewrite off, primary-key index scan with it on,
and identical counts for equality and range predicates.

`scripts/pg-live-test.ps1` starts a throwaway PostgreSQL 18 cluster,
applies `results/pg-extension.sql`, and asserts 200 rows, five partitions,
and an `EXPLAIN` plan that names only `events_p3`.

## 15. Distributed runtime

`DistributedGenerator` coordinates every monotonic counter through a
`CounterAllocator`. Each counter field is an independent dimension with its
own allocation pointer and leases in the same durable state. The allocator
grants disjoint blocks concurrently to different nodes: the persisted pointer
advances before a lease is returned, so a crash can waste the rest of a block
but can never reuse it.

- `Lease { epoch, dimension, node_id, tick, start, end_exclusive, expires_at_ms }`
  is a fenced block for one tick in one dimension. For a given node and
  dimension, reacquisition supersedes the older record.
- `InMemoryCounterAllocator` persists the whole state (per-dimension
  sequence, next tick, next counter, active leases) through a
  `DurableStore` before returning. `MemoryStore` snapshots simulate crashes;
  `FileStore` writes a sibling temp file, fsyncs it, renames, and (on Unix)
fsyncs the parent directory so the rename is durable. Version 2
  single-dimension state migrates when the layout still has one counter.
- `HybridLogicalClock::tick/observe` keeps the physical component
  non-decreasing under backward wall-clock jumps and moves past remote
  timestamps.
- The generator aligns all dimension leases to one tick per ID and reacquires
  when a block is exhausted, its tick advances past the lease tick, or the
  lease expires. It never emits from an expired lease.
- One allocator instance serves one layout, holding every counter dimension.
- The JS entry points expose `DistributedGenerator` over a synchronous
  host allocator object. Numbers cross as JS doubles, so counter ranges above
  2^53 need a Rust-side allocator.
- `HttpCounterAllocator` calls `serve_counter_allocator` over HTTP.
  The server is a thin front end over `InMemoryCounterAllocator`, so the
  persisted-before-return invariant is unchanged. Wire errors map back to
  `AllocError` kinds (stale/expired/invalid/store). The client retries a
  transport failure (connect/reset/incomplete response) exactly once;
  application errors are never retried. A retried acquire is safe: the
  first attempt's lease, if the server processed it, was persisted before
  return and is superseded by the reacquisition's higher epoch, so at most
  one block is wasted and no range is ever reused
  (`http_allocator_retry_after_dropped_response_does_not_double_lease`).
- Multi-host evidence (`scripts/multi-host-allocator-test.ps1`, Podman):
  server container with the store volume plus two client containers on an
  isolated network; clients SIGKILLed mid-stream and restarted, server
  SIGKILLed and restarted on the same volume. 30,062 IDs across five
  segments, all unique (`results/multi-host-allocator.json`).

`crates/genoid/tests/distributed.rs` checks three interleaved nodes under
skewed clocks, snapshot restart, file-store reopen, expiry fencing, and tick
exhaustion, and two-counter layouts local and after snapshot restart.
`crates/genoid/tests/distributed_http.rs` checks the HTTP allocator directly
and as multi-process chaos tests (single- and two-counter): workers are killed
mid-block, one is restarted, and no counter value is reused.

## 16. Conformance

The Rust conformance suite is `crates/genoid/tests/conformance.rs`. It
checks:

- exact bounded draws for small and large bounds;
- uniform allowed-set and range output;
- fixed fields written without a constraint;
- counter stall and reset on tick exhaustion, in both the stateful and the
  one-shot batch path;
- clamped clock under regression;
- constraint satisfaction across every shipped layout;
- `validate_id` accepts generated IDs and rejects corrupted fields;
- deterministic seeded batches;
- uniqueness over 100k IDs;
- direct v8 uniqueness and version bits;
- rejection of every invalid-layout class in section 3.

The registry suite is `crates/genoid/tests/registry.rs`; it checks stable
fingerprints, offset/constraint/name sensitivity, name-collision rejection,
and every migration verdict.

The distributed suite is `crates/genoid/tests/distributed.rs`; see section 15.

The three-engine browser matrix is `scripts/browser-matrix.py`; CI runs it
on 3 OS x 3 engines and consolidates the cells into `browser-nine-env`,
archived as `results/browser-nine-env.json`. Each cell validates 10,000
version-8 IDs with zero collisions and no page errors.

An implementation is conformant when it passes the same vectors and rejects
the same invalid layouts. The shared vectors regenerate byte-for-byte under
the golden stream models below; `conformance/genoid_conformance.py`
implements them and CI compares all sixteen committed streams exactly.

### Golden stream regeneration

All sixteen streams in `golden/` hold 1,000 UUIDs generated with seeds
`(0xDEADBEEF, 0x4F15F00D)` at fixed time `1_700_000_000_000` ms, over the
completed shipped layouts (section 10 completion; the two-parent model
uses the historical completion whose covered set is bits 48-51 and 64-65
only).

Single-parent streams (`*-single-parent.txt`) use SplitMix32
(state `seed0 * 0x9E3779B9 + seed1 mod 2^32`; each step adds `0x9E3779B9`
and applies the finalizer multipliers `0x85EBCA6B` then `0xC2B2AE35`, bytes
little-endian per draw). One 34x1024-byte pool is filled up front; each
entry uses its first 16 bytes with timestamp/fixed written, a pool-level
monotonic pass, then repair: bounded groups (adjacent bounded fields whose
outcome product fits u32) are joint-redrawn only when a member is invalid,
via a 1024-byte uniform pool with u32 rejection-modulo bounded draws;
ungrouped fields take an allowed-set pick when invalid, min/max clamps,
and the monotonic counter (first use `raw % 2^(len-1)`, then global
increment modulo `2^len`, counters keyed `<layout>:<field>`).

Two-parent streams (`*-two-parent.txt`) are the historical xorshift128+
model: state `(s0, s1)`, step `t = s1; t ^= t<<23; t ^= t>>>17; t ^= s0;
t ^= s0>>>26; s0 = s1; s1 = t`, emitting `s1` little-endian. The same
34-byte-stride pool holds per entry parents A/B (16 bytes each) and a
u16-LE field-select. Each parent receives structured writes from its own
snapshot cursor (timestamp = fixed time; counter = a global increment
modulo `2^len` shared across both parents; shard = rejection pick from
snapshot bytes; node = width-matched draw). The child crosses over per
field by the select bits; no repair pass runs (no constrained random
fields in the shipped layouts).

Shipped streams (`shipped-*.txt`) are produced by the shipped Rust
`StructuredGenerator` with `SeededRng` (SplitMix32 finalizer `0x85EBCB6B`
then `0xC2B2AE35`). Each identifier draws 16 bytes for parent A, 16 for
parent B, and 8 for the selector. The counter is initialized with an exact
bounded draw over `[0, 2^(len-1))`, advanced, and written into both
parents; each parent and the child are repaired in layout order with exact
Lemire u64 draws (keep when already admissible); the child crosses over per
field by the selector; version and variant are stamped. The independent
Python implementation regenerates all three streams byte-for-byte, and
`crates/genoid/tests/shipped_golden.rs` pins them to the production path.

Joint streams (`shipped-joint-*.txt`) use `JointGenerator`: one exact index
over the product of the constrained domains and the filler space is drawn by
the bit-reservoir Fast Dice Roller of section 4.3 from one persistent
reservoir, decoded by mixed-radix divmod, and the filler is placed by run-wise
bit scatter; counters initialise once before the first identifier and follow
section 7. Leftover reservoir bits carry across identifiers. The independent
Python implementation regenerates all three streams byte-for-byte, and
`golden/SHA256SUMS` pins the regenerated files.

Compiled streams (`compiled-*.txt`) draw 16 fresh SplitMix32 bytes (same
constant as single-parent) per UUID. Tick resolution seeds monotonic
counters as `raw % 2^(len-1)` then increments modulo `2^len`. Bounded
groups are always joint-redrawn from the uniform pool. Remaining fields
take tick/fixed/raw-or-allowed-pick values with min/max clamps. Version
and variant bits are stamped in all five stream families.

An independent Python implementation (`conformance/genoid_conformance.py`,
standard library only) implements sections 1-8 from this document alone. It
validates the committed golden corpus (canonical v8 form and uniqueness for
every stream, full layout validation for the dbkey streams of section 2,
SHA256SUMS integrity), the section 4 bounded-draw vectors, the section 3
invalid-layout classes, and the section 7 counter/clock properties. CI runs
it on every push; the archived result is `results/conformance-python.json`.

The shipped Rust core is also machine-checked with Kani
(`crates/genoid/src/kani_proofs.rs`, `#[cfg(kani)]`): `bounded_u64` range and
rejection-consumption over the full u64 domain, multiply-high equality
over graded domains (48-bit inputs for n <= 1024, 62-bit inputs for
n <= 1024, and full 64-bit inputs for n <= 4096; n > 4096 at any width rests on the Lean
bijection plus boundary-value deterministic tests in
`crates/genoid/tests/lemire_vectors.rs`),
`bounded_u128` mask-rejection at fixed 65-bit and 101-bit bounds and for
symbolic n in (2^64, 2^128], the allocator allocation-pointer transition extracted as
`alloc_transition` (the same transition `lean/Genoid/Alloc.lean` models),
and the lease fencing core (`lease_matches` characterization and
`renew_transition` branch correctness) used by `renew`/`validate`, plus
`signature_message` framing for registry signing, and the hybrid-logical-
clock cores (`hlc_step` strictly increases below the saturation corner;
`hlc_observe` dominates the remote timestamp unconditionally and the
local one except at `(u64::MAX, u32::MAX)`). The `FileStore` sibling
temp-path properties are unit-tested (`temp_path_for`); the fsync/rename
ordering itself (data fsync, rename, then parent-directory fsync on Unix)
is covered by the crash/chaos suites, not model-checked.
Registry signature byte-exactness is cross-checked by the Python
implementation against a Rust vector (section 10). The registry layout
codec is covered by exhaustive deterministic tests (roundtrip over the
shipped layouts, every truncation point, every single-byte tamper);
symbolic Kani harnesses over the heap-heavy codec did not terminate and
were replaced by these tests, which caught a capacity-overflow in
`decode_constraint` (allowed-count now bounded by remaining bytes before
allocation). The same exhaustive pattern covers the remaining codecs:
`AllocState` encode/decode (roundtrip over a representative two-lease
state, every truncation, every single-byte tamper); the codec's byte core
(`put_u128` + `Cursor::u128` roundtrip, `Cursor::take` bounds and position)
is additionally Kani-proven, the signed registry
state (every byte flip and every truncation fails load), `FileStore`
save/load/overwrite semantics, and HMAC-SHA256 against RFC 4231 vectors
(cases 1, 2, and the long-key case 6). The HMAC pad construction
(`hmac_inner`) is additionally Kani-proven for any key of length at most
64 (ipad/opad are the key XOR the RFC 2104 constants, zero-padded); the
SHA-256 compression itself is the `sha2` crate and is not modelled.
CI reruns the main harnesses on every push and the long probes on manual
dispatch; archived results are in
`results/kani-proofs.json`.

## 17. Non-goals in v1

- Embedding a layout identifier in the UUID.
- Cross-language canonical JSON (the JS builder is a convenience over the
  Rust/WASM engine).
