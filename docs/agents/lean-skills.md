# Lean skills applicability

`leanprover/skills` is pinned at `7d3da02` and installed under `.agents/skills/`
(gitignored). `lean-proof` governs work in `lean/`. The other eight target upstream
work this repository does not do; each row states the precondition and the check.

| Skill | Applies when | This repository |
|---|---|---|
| `lean-proof` | proving in Lean | applies: 114 theorems in `lean/Genoid` |
| `lean-setup` | building the `leanprover/lean4` compiler itself | no `CMakeLists.txt`, no `src/lean`; `lean/` is a Lake package |
| `lean-mwe` | preparing an upstream Lean bug report | no `#guard_msgs`, no lean4 or mathlib issue filed |
| `lean-bisect` | bisecting compiler nightlies | no `script/lean-bisect`; one pinned release toolchain |
| `lean-pr` | a PR to `leanprover/lean4` | remote is `mmmmaharshi/geno-id`; commits use `[component]`, hook-enforced |
| `mathlib-build` | a Mathlib dependency | `lean/lake-manifest.json` has `"packages": []` |
| `mathlib-pr` | a PR to `leanprover-community/mathlib4` | no Mathlib dependency |
| `mathlib-review` | reviewing a Mathlib PR | no Mathlib dependency, no Mathlib PRs |
| `nightly-testing` | a `nightly-*` toolchain or Mathlib nightly CI | toolchain is `leanprover/lean4:v4.33.0` |

Verify the facts:

    test ! -e CMakeLists.txt && test ! -e src/lean
    ! grep -rq '#guard_msgs' lean/Genoid
    test ! -e script/lean-bisect
    git remote get-url origin
    grep -q '"packages": \[\]' lean/lake-manifest.json
    grep -q 'v4\.33\.0' lean/lean-toolchain

If a precondition becomes true, apply that skill. For example, adding a Mathlib
dependency makes `mathlib-build`, `mathlib-pr` and `mathlib-review` live.
