---
title: "Structured Identifiers with Relational Constraints and Derived Fields"
subtitle: "Exact uniformity, capacity, adversarial integrity, and constraint graphs"
author: "Padala Manohar Maharshi"
date: "2026-12-11"
---

Status: theory note + measured prototype + TLA+ model (GenoID research)

## Abstract

GenoID's repair pass is exact for per-field constraints. This note extends it in two
directions that the published model does not cover: **relational constraints** (an
arbitrary allowed set of tuples across several fields, not just a Cartesian product)
and **derived fields** (fields computed from the free fields, such as a keyed
checksum). We give the admissible-set bijection, the exact-uniformity theorem, the
capacity and collision bound, and the integrity bound for keyed derived fields. The
published per-field and packed-group constructions are the special case where the
relation is Cartesian and the derived set is empty. A prototype measures 200,000
identifiers: 200,000/200,000 checksums verify, the eight allowed tuples pass a
chi-square test with df 7 (7.39), 1,000/1,000 tampered identifiers are rejected, and
a forger without the key succeeds 14 times in 1,000,000 attempts against a 2^-16
bound. A constraint-graph extension is exactly samplable at bounded treewidth and
#P-hard at unbounded treewidth; a TLA+ model checks the sampler's support and the
dynamic-programming count.

## 1. Definitions

A **relational layout** is

    L = (F, G, R, D, r)

where

- `F` is a set of fields with disjoint bit ranges; field `i` has width `ℓ_i` and
  admissible set `A_i` (with `|A_i| ≤ 2^{ℓ_i}`);
- `G ⊆ F` is a **relational group** and `R ⊆ ∏_{i∈G} A_i` is its allowed relation;
- `D` is a set of **derived fields**, each with a function `f_d` over the free
  fields, occupying `t_d` bits;
- `r` is the number of free random bits (disjoint from all fields and the forced
  version/variant bits).

The **admissible set** is

    A(L) = { x : x_i ∈ A_i, x_G ∈ R, x_d = f_d(x_free), forced bits fixed }.

The **capacity** is `H(L) = log2 |A(L)|` bits. The **density** is `H(L)/128`.

## 2. Theorem (relational exact uniformity)

If the generator draws `g ∈ R` uniformly, each `x_i ∈ A_i` (for `i ∉ G`)
uniformly and independently, and the `r` free bits uniformly, and sets
`x_d = f_d(x_free)`, then the output is uniform on `A(L)`, and

    |A(L)| = |R| · ∏_{i∉G} |A_i| · 2^r.

**Proof.** Define

    φ : R × ∏_{i∉G} A_i × {0,1}^r → A(L)

by writing the relational tuple into `G`, the independent field values into
`F \ G`, the free bits into the random positions, and the derived fields as
`f_d` of the result. `φ` is injective: the fields are disjoint, so the input can
be read back from the free positions, and the derived fields are determined. `φ` is
surjective: every `x ∈ A(L)` has its `G`-tuple in `R`, its other fields in
`A_i`, and its free bits in `{0,1}^r`, and its derived fields equal `f_d` by
admissibility. The input distribution is uniform over a set of size
`|R|·∏_{i∉G}|A_i|·2^r`; a bijection preserves uniformity, so every admissible
identifier has probability `1/|A(L)|`. ∎

The proof is the same keep-plus-redraw argument as the published per-field theorem,
lifted from one field to a relation. The relational group is drawn with **one**
bounded draw over `|R|`, not per-field rejection.

## 3. Theorem (derived fields and integrity)

Let `D` be derived fields with total width `t = Σ t_d`, each a function of the
free fields.

1. **Uniformity and capacity.** The derived fields do not add entropy: the number of
   distinct identifiers is `|R|·∏_{i∉G}|A_i|·2^r`, and the output is uniform on
   `A(L)`. The capacity is `H(L) = log2|R| + Σ_{i∉G} log2|A_i| + r`.
2. **Keyed integrity.** If `d = HMAC_k(x_free) mod 2^t` and `HMAC` is a PRF, then
   any adversary without `k` that makes `q` verification queries produces a valid
   `(x, d)` for a free value it did not obtain with probability at most
   `q·2^{-t}` (union bound). The check detects any modification of the free fields
   with probability `1 - 2^{-t}`, and it does not prevent replay or copying.

**Proof.** (1) The derived positions are determined, so `φ` remains a bijection on
the free domain; the count and uniformity follow from Theorem 1. (2) The forgery
event requires predicting the PRF output on a fresh input; each guess succeeds with
probability `2^{-t}`, and `q` queries give the union bound. The detection claim is
the same event on a modified input. Replay is outside the check: the identifier is
not secret, so a holder can copy a valid one; replay protection needs a nonce,
nullifier, or freshness channel, not a derived field. ∎

## 4. Theorem (capacity and collision)

For a relational layout,

    H(L) = log2|R| + Σ_{i∉G} log2|A_i| + r,

    r = 128 - Σ_i ℓ_i - t - 6

(the 6 forced version/variant bits belong to neither the fields nor the filler). The
birthday 50% collision count is `n_50 ≈ 2^{H(L)/2}` (up to the `1.1774` constant).
The relational constraint costs

    log2( ∏_{i∈G} |A_i| / |R| )

bits relative to the Cartesian case, and the derived fields cost `t` bits. The
published residual formula is the `|R| = ∏_{i∈G}|A_i|`, `t = 0` special case; with
derived fields it overcounts the usable residual by `t`.

## 5. Special case: the published GenoID model

The GenoID repair paper's layout is

- `G` a single field or a packed Cartesian group: `R = ∏_{i∈G} A_i`, so the
  relation costs zero and `|R| = ∏ |A_i|`;
- `D = ∅`, so `t = 0`;
- per-field keep-plus-redraw for allowed/range fields.

Thus the published exact-uniformity theorem is Theorem 1 with a Cartesian relation.
The non-Cartesian relation and the derived field are genuinely new: the published
algorithm has no joint draw over an arbitrary relation and no notion of a computed
field.

## 6. Constraint graphs

A layout's constraints form a factor graph: fields are vertices, each relation is a
factor. The published per-field layout has treewidth 0; a packed group and a chain
of binary relations have treewidth 1; a cycle has treewidth 2. The exact sampler is
variable elimination: compute the completion counts `Count(i, v)` and draw each
field conditionally, `Pr(v | prefix) ∝ Count(i, v)`.

**Theorem 4 (bounded treewidth).** For a factor graph of treewidth `w`, domain size
`d`, and `n` fields, the counts and one exact sample take `O(n d^{w+2})` time and
`O(n d^{w+1})` space; the conditional draw is uniform over the admissible set.

**Theorem 5 (hardness).** For unbounded treewidth, exact counting and sampling are
#P-hard: proper 3-coloring of a 3-regular graph is #P-complete, and a layout can
encode it as a 3-field relation. No polynomial exact sampler exists unless FP = #P.

Measured (`genoid-theory/results/genoid-graph.json`): path `n=8` with 384 solutions,
total variation 0.0165; cycle with 258 solutions, 0.0132; dense `K_{4,4}` with 90
solutions needs 72.1 rejection draws per sample. The exact path/cycle sampler uses
8 conditional draws per identifier.

## 7. Prototype

Layout (128 bits):

| Part | Bits | Entropy |
|---|---|---|
| relational group A,B (4+4) with 8 of 16 tuples | 8 | 3 |
| keyed derived check (HMAC-SHA256, 16-bit truncation) | 16 | 0 |
| free random filler (24 + 12 + 62) | 98 | 98 |
| forced version/variant | 6 | 0 |
| **total** | **128** | **101** |

Mechanism: one bounded draw over the 8 allowed tuples, uniform draws for the free
fields, HMAC-SHA256 over the identifier with the check field cleared, truncated to
16 bits. Verification recomputes the HMAC; the key is required.

Measured (`genoid-theory/results/genoid-theory.json`, 200,000 identifiers):

```
verified            200000 / 200000
tuple chi-square    7.391 (df 7; p ≈ 0.39)
collisions          0
tampered rejected   1000 / 1000
forger accepts      14 / 1,000,000  (bound 2^-16 = 15.26 expected)
capacity            101 bits  (no relation: 102; no check: 117)
50% collision       1.59e15
generation          0.73 us / id
verification        0.21 us / id
```

**Trade-off.** The 16-bit check costs 16 bits of collision space (117 → 101 bits)
and buys a 2^-16 integrity bound. A design chooses `t` from the threat model:
a 32-bit check leaves 85 bits of capacity and a 2^-32 forgery bound. The relational
constraint costs 1 bit in this example (3 bits for 8 tuples instead of 4 for the
full 4×4 product).

## 8. Formal model

`formal/ConstraintGraph.tla` models the sampler's support and the dynamic-programming
recurrence for `N=4`, `D=3`, relation `(a+b) mod 3 ≠ 0`. TLC (v1.7.4) checks
`TypeOK`, `Valid` (every completed sample satisfies the relation) and
`CountMatches` (the DP count equals the enumerated count): 70 states generated,
46 distinct, "No error has been found." The model checks the support and the
count; Theorem 4 is the probabilistic argument.

`lean/Genoid/Relational.lean` machine-checks the free-component bijection for a
relation, free fields, random bits, and one deterministic derived field: `out`
and `inv` are mutually inverse, so `out` is bijective. This is the counting step
behind Theorem 1; the probabilistic transfer and the treewidth sampler remain
outside Lean.

`lean/Genoid/GraphCount.lean` proves the integer capacity count
`P * F * 2^r`, the path transfer recurrence, cycle closure, row elimination for
the `3x3` grid, and the `K_{4,4}` colour count. It proves the measured numerals
`384`, `258`, `246`, and `90`; a CI check compares them with the Rust artifact.
These are instance proofs and a counting recurrence, not a formal refinement of
the Rust sampler.

`lean/Genoid/Conditioning.lean` proves the general recursive-conditioning
recurrence: for an arbitrary factor list, elimination order, and partial
assignment, early pruning on a decided false factor does not change the count.
The frontier-memoization bound is the remaining complexity theorem; the current
result is the recurrence's correctness, not its treewidth bound.

It also defines the frontier and proves the separator property: every variable
in the scope of an active factor is either still in the elimination order or in
the frontier. This is the condition that makes frontier memoization sound.
`lean/Genoid/Memo.lean` proves the frontier-locality theorem: two consistent
states that agree on the frontier have equal recursive-conditioning counts. This
is the core of memoized count equality. The cache wrapper is implemented, and
`countMemo = countFrom` is machine-checked for the empty-cache run; the
`O(n d^{w+1})` width bound remains open.

## 9. Open problems

1. **General constraint graphs.** A single relation and derived fields are
   decomposable. The theory prototype implements path and cycle sampling; the
   shipped library uses exact recursive conditioning with min-fill order and
   frontier memoization for overlapping relations over field-constraint domains.
   A machine-checked proof of Theorem 4 remains, and general relations that are
   not encoded as allowed tuples remain outside the construction.
2. **Capacity-optimal allocation with derived fields.** The published planner
   optimizes weighted completion time. With derived fields and relational
   constraints, a capacity-optimal planner must choose `t`, the relation encoding,
   and the residual jointly; this is a knapsack/ILP, not Smith's rule.
3. **Chosen-message integrity.** The `q·2^{-t}` bound assumes a PRF and a
   non-adaptive corruption model. A full game with adaptive queries, key exposure,
   and multi-issuer keys is open.
4. **Machine-checked proofs.** The relational bijection behind Theorem 1, the
   integer capacity count, the measured graph counts, the pruning step of
   recursive conditioning, the frontier separator property, frontier locality, and
   `countMemo = countFrom` are machine-checked in Lean. The TLA+ model checks a
   finite path instance. The width bound, the probabilistic transfer, and the
   published per-field theorem remain.
5. **Adversarial collisions.** The birthday bound is for honestly generated
   identifiers. An adversary who can submit identifiers can copy an existing one;
   freshness/nullifier mechanisms, not a derived field, are the defense.

## 10. Availability

Reference implementation, conformance tests, and measured artifacts:
<https://github.com/mmmmaharshi/geno-id> (MIT). The archived release is
doi:10.5281/zenodo.24507837. The companion Internet-Draft is
`draft-genoid-structured-uuidv8-00`.

## 11. Scope and limitations

This note covers exact uniform generation under a relation and keyed derived fields,
the capacity and collision bound, and exact sampling for factor graphs of bounded
treewidth. It does not cover relations outside the factor-graph model, a general
treewidth implementation, a machine-checked proof of the sampling theorem, or
deployment measurements. The empirical results come from a standalone prototype;
the shipped library implements the relational layout and the exact disjoint and
overlapping samplers, and conformance tests cover the measured instances. The
formal model checks a finite path instance, not the general theorem.
