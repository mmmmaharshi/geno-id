# Entropy proof boundary (ticket #77, map #75)

Question: what can Kani (model checker over finite traces) prove about
entropy handling, versus what must stay axiom plus empirical evidence?

## Axiom (exact statement)

> The OS CSPRNG behind `getrandom` returns independent, uniformly
> distributed bytes on every successful call, and any failure aborts
> generation rather than degrading it. All unpredictability,
> next-bit, collision-bound, and min-entropy claims rest on this
> assumption, which no in-repo proof discharges.

Code basis: `crates/genoid/src/rng.rs::fill_random` fills via
`getrandom::fill_uninit` with a `getrandom::fill(...).expect(...)`
fallback — failure panics, never silent weak output. Paper basis:
"The OS CSPRNG is assumed reliable (RFC 9562 §8)" (`paper/paper.tex`,
Confidentiality and Authentication). This matches GLOSSARY.md
"Proven security claim": a security statement needs threat model +
formal argument + empirical evidence *at the claimed scope* — the
formal argument here bottoms out at the axiom above.

Kani consequence: Kani reasons over finite, bounded traces with the
environment stubbed. It cannot observe the OS entropy pool, so any
harness must stub `fill_random` with nondeterministic-but-symbolic
bytes. Whatever Kani proves downstream is therefore *conditional*:
"given axiom-satisfying input bytes, the plumbing preserves the
stated invariant." Kani can never prove the input bytes are actually
unpredictable.

## Per-source disposition

| Source | Kani-provable (finite-trace property) | Must stay axiom / empirical (test only) |
|---|---|---|
| `getrandom` / OS CSPRNG (`rng.rs::fill_random`) | Nothing about entropy. Only: panic-on-failure path, full-buffer write (no uninit leak). | AXIOM (above). No proof possible in-repo. Tested only by "it ran" + collision-freeness counts. |
| `SeededRng` / Mulberry32 port (`rng.rs`) | YES: determinism (same seeds → byte-identical output), no-panic on any length, wrapping arithmetic never UB, little-endian 4-bytes-per-draw layout. Test/verification-only by design (doc comment: "test and golden-vector use only"). | Its *statistical quality* is NOT proven by determinism proof; covered by golden vectors + NIST battery empirically. Must never be mistaken for CSPRNG evidence. |
| Downstream plumbing (`pool.rs`, `generators.rs`, structured repair) | YES, all conditional on axiom-satisfying inputs: (a) memory safety / no-panic, no OOB (`mut_pos % 16`, `cut % 16`, disjoint crossover copies); (b) version/variant nibble forcing always holds (`child[6] % 16 + 0x80`, `child[8] % 64 + 0x80`; v4/v7/hash equivalents); (c) crossover+mutation touches exactly one byte, determinism given fixed pool buffer; (d) `BoundedDraw` (Lemire multiply-high / mask-reject) exact uniformity `Pr[a_i] = 1/m` *given a uniform draw* — the uniformity step is proof, the draw's uniformity is axiom; (e) timestamp prefix round-trip (`gen_v7_at` writes the 48-bit prefix it was given). | Entropy *preservation direction* is a one-line information-theoretic inequality, not a Kani property: deterministic post-processing never adds entropy, `H(g(X)) <= H(X)` (paper §Entropy preservation). Pooling is measure-preserving (identical distribution), GA is entropy-neutral-to-negative per project findings (ablation + degraded-source results in AGENTS.md). No Kani harness can upgrade this to "output is unpredictable" — that is the axiom again. |
| NIST SP 800-22 / dieharder / SmallCrush / PractRand | NOTHING provable. Statistical batteries are empirical sanity checks over samples, not proofs over the generator. | Empirical only — and explicitly non-certifying: SP 800-22 is withdrawn (paper §NIST: "Sanity check only, not certification"); PASS is necessary, not sufficient, for security (paper Validity). Expect ~1% Type-I noise at α=0.01 (project's rank-scan correction; 7/615 ≈ 1.1% fails = noise). Seeded campaigns, 100 frozen seeds + one unseeded arm, archived draws — all raise confidence, none discharge the axiom. |

## What Kani harnesses should therefore assert (and not assert)

Assert: no-panic on all entry points; nibble invariants (`b[6] >> 4 == 0x8`,
`b[8] >> 6 == 0b10`) for every pool entry / generator; `cut, mut_pos < 16`;
single-byte mutation; `SeededRng` determinism; `BoundedDraw` exact uniformity
conditional on uniform input; `gen_v7_at` prefix round-trip; repair keeps
admissible values admissible.

Never assert: "output is random / unpredictable / high-entropy / NIST-passing
for all inputs." Those quantify over the OS pool, outside Kani's trace
semantics. Claiming them as proven would violate the GLOSSARY "Proven
security claim" scope rule.

## One-line resolution

Kani owns the finite plumbing (safety, determinism, nibbles, exact
conditional uniformity); the OS CSPRNG owns the entropy (axiom); NIST owns
only a necessary-but-insufficient empirical sanity signal.
