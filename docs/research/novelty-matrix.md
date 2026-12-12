# Novelty matrix

Goal: separate GenoID from fixed UUID layouts and from constrained-generation work.
This is a source comparison, not a benchmark.

| Scheme | Declarative multi-field layout | Per-field exact constraints | Cross-field relation | Keyed derived tag | Machine-checked uniformity |
|---|---|---|---|---|---|
| RFC 9562 v4 | No | No | No | No | No |
| RFC 9562 v7 | Fixed timestamp layout | No | No | No | No |
| RFC 9562 v8 prior art (Microshard, pg_uuid_v8) | Fixed, hand-coded | No | No | No | No |
| ULID | Fixed timestamp + random | No | No | No | No |
| KSUID | Fixed timestamp + random | No | No | No | No |
| Snowflake | Fixed timestamp + node + sequence | No | No | No | No |
| TypeID | Fixed prefix + suffix | No | No | No | No |
| MongoDB ObjectId | Fixed timestamp + machine + counter | No | No | No | No |
| Source-Known Identifiers | Fixed three tiers | No | No | No | No |
| QuickCheck / constrained generators | No identifier layout | Arbitrary predicates | Possible | No | No |
| GenoID | Yes, typed fields | Yes, exact bounded draw | Yes, exact joint relation | Yes, keyed HMAC tag | Yes, Lean proofs |

## What is genuinely new

GenoID combines four things that the prior systems keep separate:

1. a declarative RFC 9562 v8 layout with typed fields;
2. exact bounded-draw repair for per-field constraints;
3. exact joint sampling for a relation over several fields;
4. a keyed derived integrity field, with machine-checked uniformity and counting.

Fixed-layout systems already embed structure. Constrained-generation work already
handles arbitrary predicates. The new result is the identifier-specific
combination and its exactness/counting guarantees, not the mere idea of putting
structure in a key.

## What is not claimed

- Not the first UUID with embedded structure.
- Not the first constrained random generator.
- Not the first keyed integrity tag.
- Not a replacement for RFC 9562; it fills the v8 space the RFC leaves open.

## Sources

- RFC 9562, Sections 5.7 and 5.8.
- ULID specification, KSUID, Snowflake, TypeID, MongoDB ObjectId.
- Microshard and pg_uuid_v8 prior art.
- Source-Known Identifiers.
- QuickCheck and constrained random generation literature.
