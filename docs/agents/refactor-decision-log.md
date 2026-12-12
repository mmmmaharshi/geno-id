# Refactor decision log

Goal: untangle the GenoID workspace without changing intended behavior.

## Fixed

- **One generation plan.** Single-shot, batch, stream, and distributed paths now
  use `LayoutPlan`; `compose_with_counters` is the only compose body.
- **One forced-bit authority.** Version/variant bytes, forced bits, masks, and
  the v8 predicate live in the UUID module. The false reservation of bits 66-67
  was removed; multitenant random space is back to 102 bits.
- **Parameterized database-key layout.** Shipped, shard-first, off-56, versioned,
  and PostgreSQL sweep dbkey variants derive from `DbkeySpec`.
- **One statistics source.** t-critical and chi-square live in `genoid-stats`;
  bench uses them. The archived export harness keeps its mean/CI helper local so
  the frozen result files stay reproducible.
- **One clock and entropy source.** Baselines use the generators' clock and the
  shared entropy fill.
- **One field-type tag map.** Layout hashing and registry encoding use
  `FieldType::tag` / `from_tag`.
- **Validation rejects ignored constraints.** Fixed fields with constraints and
  counters with allowed/min/max are rejected instead of silently ignored.
- **DB benchmark layout hoisting.** Structured layouts are built before the timed
  insert loop, not per row.
- **Dead and misleading artifacts removed.** The hardcoded showdown dashboard,
  alternate Springer paper copy, duplicate smoke block, and self-hashing
  manifest entries are gone. The browser consolidator now fails on bad JSON.
- **Selected comments and tests cleaned.** Restating comments removed; filler
  assertions and the tautological compiled/uncompiled test removed; weak test
  renamed to what it checks.

## Remaining known issues

- Three hand-written JS entrypoints still duplicate the wrapper API; layout
  constants exist in Rust and JS.
- Artifact-write and temp-dir code is still repeated across export and bench.
- Lease/error JSON and binary codecs remain separate implementations.
- The public planner IR is still re-exported as a stable surface.
- Some export benchmark loops still hand-compose instead of using the public
  generator.

These are recorded, not silently fixed.

## Verification

- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `npm run bridge`
- `./scripts/build-paper.sh`
- `bash submission/verify.sh`
- `cargo run -q -p genoid-tool -- gates`
