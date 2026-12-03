# Kani patterns for bit-layout Rust code (genoid shape)

Wayfinder research ticket #76, part of map #75. Question: what Kani harness
idioms prove bit-layout Rust correct with CI-friendly cost?

## Version + install (checked 2026-12-03)

- Latest Kani: **0.68.0** (16 Sep 2026, toolchain `nightly-2026-08-21`,
  CBMC 6.11.0). Source: `model-checking/kani` releases page.
- Install: `cargo install --locked kani-verifier` then `cargo kani setup`
  (payload lands under `~/.kani/`, overridable via `KANI_HOME`).
  Source: Kani install guide.
- **No Windows prebuilt.** Official binaries cover only
  `x86_64-unknown-linux-gnu` and macOS (Intel + Apple Silicon); anything
  else must build from source. Source: Kani install guide.
  Consequence for this repo (Windows dev box): run Kani under **WSL2/Ubuntu**
  locally, and run it in CI on **Ubuntu runners only**.
- CI: official `model-checking/kani-github-action` (`runs-on: ubuntu-*`,
  `with.args` for `cargo kani` flags, optional `--sarif` upload to Code
  Scanning). FAQ's own advice for slow suites: move Kani to a **scheduled**
  workflow instead of per-PR. Source: Kani GitHub-CI doc.

## Harness idioms that fit this codebase

Kani checks panics, arithmetic overflow, and OOB indexing with **zero
annotations**; `assert!` is the property, `kani::any()` builds the symbolic
input, `kani::assume` is the precondition, `kani::cover!` confirms a branch
is reachable (guards against an `assume` that empties the input space).
Source: Kani nondet-variables tutorial; ASE'26 Kani paper.

Recommended pattern for `crates/genoid` (pure bit-fns first, entropy last):

1. **Leaf proofs, concrete layouts, symbolic bytes.** Target
   `read_bit`/`write_bit`, `get_field_value`, `write_field_value`,
   `copy_field`, `force_version_variant`, `mask_u128`/`shift_u128`,
   `uuid.rs` parse/format. Harness shape:
   `#[kani::proof] + #[kani::unwind(N)]`, symbolic `[u8; 16]`, concrete
   `V8Field`/shipped layout (`dbkey`, `multitenant`, ...), `assume` field
   ranges valid, `assert!` roundtrip/nibble properties.
2. **Never feed real entropy.** `fill_random`/`getrandom` is outside the
   prover; harnesses use fixed bytes or `kani::any()` arrays, and seeded
   paths (`SeededRng`) where determinism is needed.
3. **Watch `read_field_u64`.** It silently truncates fields wider than 64
   bits (documented behavior, cf. the 40-bit `wide` regression test).
   Harnesses must `assume(f.length <= 64)` for it, or assert against
   `get_field_value` (u128) as the oracle.
4. **Defer contracts.** Function/loop contracts (`requires`/`ensures`/
   `loop_invariant`, `stub_verified`) lift bounds to unbounded proofs
   (ASE'26 paper), but they are the newest, still-stabilizing surface
   (0.68.0 stubbing/contract stabilization work). Bounded unwind covers
   every loop below; revisit contracts only if a harness times out.
5. **Gate harnesses with `#[cfg(kani)]`.** The `kani` crate is not a normal
   crates.io dependency, so normal `cargo test`/clippy runs stay untouched.
   Source: Kani nondet-variables doc.

## Unwinding bounds for the 16-byte UUID paths

| Code | Loop | Bound |
|---|---|---|
| `get/write/copy_field`, `read_field_u64` | `0..f.length`, length ≤ 128 | `max length + 1` per harness (≤ 129 worst case; ≤ 49 for shipped layouts, widest real field is 48-bit timestamp / 40-bit `wide`) |
| `validate_layout` | per-field `0..f.length` + 128-wide `covered` scan | inner 129, outer `#fields + 1` |
| `complete_layout` | `while i < 128` gap scan | 129 |
| `repair_constraints`, `compose_structured_compiled` | per-field, integer ops only, no inner loop | `#fields + 1` (small) |
| `uuid.rs` parse/format | fixed 16/32/36 iterations | 17/33/37 |

Practical rule: one harness per shipped layout with its concrete max field
width as the unwind (e.g. `#[kani::unwind(49)]` covers dbkey), plus a single
worst-case harness at 129 for the generic `length ≤ 128` claim. Kani fails
the unwinding assertion instead of silently under-checking, so too-low
bounds are loud, not unsound. Source: Kani `--default-unwind` doc;
unwinding-assertion behavior per Verus-vs-Kani comparison (dbggr, 2026).

## CI cost estimate

- Runner: Ubuntu only (`kani-github-action`), ~7 GB RAM ceiling, 6 h job
  cap; OOM-looking silent crashes mean "run locally" per the CI FAQ.
- Suite shape here is small (6–10 harnesses, unwind ≤ 129, trivial bit-op
  bodies, no heap/nondet-size structures): expect **~5–20 min** on a
  standard 2-core runner, dominated by CBMC solve on the two 129-unwind
  harnesses.
- Recommendation: **scheduled (weekly) workflow + `--harness` filter for
  the leaf proofs on PRs**; keep Kani out of the per-push gate path so the
  existing clippy/test/paper/evidence gates stay fast. Gate normal builds
  with `cfg(kani)` so developers never pay for the prover.

## Suggested first harnesses (in order)

1. `write`→`read` roundtrip + `force_version_variant` nibbles (unwind 49).
2. `copy_field` preserves `get_field_value` (unwind 49).
3. `read_field_u64 == get_field_value as u64` for `length ≤ 64` (unwind 65).
4. `compose_structured_compiled` field-select bit picks parent bits
   (unwind `#fields + 1`).
5. `validate_layout` rejects overlap/`start+length > 128` (unwind 129).

## Sources

- Kani book: install guide, nondet-variables tutorial, GitHub-CI action doc
  (`model-checking.github.io/kani`).
- `model-checking/kani` releases: 0.68.0 notes (toolchain, CBMC 6.11.0).
- Delmas et al., "Kani: A Model Checker for Rust", ASE'26 (contracts,
  `stub_verified`, `proof_for_contract`).
- dbggr.dev "Formal verification in Rust: Verus vs Kani vs Creusot" (2026)
  (unwinding-assertion behavior, 0.68.0 date cross-check).
- This repo: `crates/genoid/src/{structured,uuid,lib}.rs`,
  `crates/genoid/Cargo.toml`.
