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