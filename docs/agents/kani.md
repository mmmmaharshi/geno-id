# Kani proofs: local, CI and long probes

The shipped proof harnesses live in `crates/genoid/src/kani_proofs.rs`
(`#[cfg(kani)]`). Verdicts and domain accounting are archived in
`results/kani-proofs.json`; the normative claim lives in spec section 16.

## What runs where

- Every push runs the main harnesses in the `kani` job of
  `.github/workflows/bench.yml` (step timeout 45 minutes).
- The long probes in that workflow (full-width and 62-bit rectangles) only
  run on `workflow_dispatch`, to keep push runs cheap.
- Full-width slice batches run in `.github/workflows/kani-probe.yml`,
  also dispatch-only, with an input
  `batches` (`all`, `257-512`, `513-1024`, `1025-2048`). Dispatch with:

  `gh workflow run kani-probe.yml --ref main -f batches=1025-2048`

## Solver choice

Default CaDiCaL bit-blasts every multiplication and stalls on the full-width
mulhi equality instances (>99 minutes without a verdict). Add
`#[kani::solver(kissat)]` to a harness to use the bundled kissat solver:
measured 570-1781 seconds per 128-wide slice in CI, and 2922 seconds for one
slice under CaDiCaL. Kani 0.68 bundles `kissat`; the attribute is documented
at <https://model-checking.github.io/kani/reference/attributes.html>.

## Reading a timeout

Slice batches redirect each harness to `kani-<harness>.txt`; the workflow
uploads those files even when a step times out, so a timeout still yields
per-slice verdicts instead of nothing. A harness without a `VERIFICATION`
line is a timeout, not a counterexample.

## Why the graded mulhi domain stops at n = 2048 / 4096

Kani proves multiply-high equality for `any x` up to `n <= 4096`; the Lean
bijection in `lean/Genoid/Bounded.lean` proves it for every `n`, so the Kani
slices are cross-checks of the shipped code, not the source of the claim.

Cost grows with the slice's `n` and is lumpy. The 4096 batch
(`kani-probe`, `2049-4096`, one runner per 128-wide slice) took between
408s and 11518s, with the slowest slice at `n` around 1537. The per-slice job
cap is 19800s. Slices above 4096 at the same width would sit in that tail and
are more likely to be killed than to finish, at hours of runner time each.

Policy: extend the graded domain only when it buys something the Lean proof
does not. A further doubling does not, so n > 4096 stays Lean-proven plus
the boundary-value deterministic tests in
`crates/genoid/tests/lemire_vectors.rs`.

The same reasoning closed the `AllocState` map/String harness: six CBMC
kills, the last a dedicated 160-minute runner SIGTERMed at 59 minutes. It is
gated behind `kani-codec-heavy` and is not worth another attempt; the
framing levels underneath it are proven individually.
