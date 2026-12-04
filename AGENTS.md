# GenoID

Novel GA-inspired UUIDv8 algorithm benchmarked against v4, v7, SHA-256 hash-derived, and Math.random baselines.

## Agent skills

### Issue tracker

Issues live in GitHub Issues. See `docs/agents/issue-tracker.md`.

### Triage labels

Role names equal label strings (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`); confirm live with `gh label list`.

### Domain docs

Domain documentation uses a single-context layout. See `docs/agents/domain.md`.
Research vocabulary is defined in `GLOSSARY.md`; use its terms in manuscripts and docs.

## Start here (next action)

1. Pick the task. Implement code → run `cargo run -q -p genoid-tool -- gates` (all nine gates in order, stops on first failure). Docs/config only → run `cargo run -q -p genoid-tool -- check-paper paper/paper.tex` + `cargo run -q -p genoid-tool -- verify-evidence .` + ask before publish.
2. After any `.rs` change, the gates are the contract. Zero errors before continuing.
3. Never push or publish without explicit confirmation.

## Project Overview

GenoID is a Rust RFC 9562 v8 UUID library + CLIs + headless browser-parity benchmark. The proposed algorithm (`geno`) is a pooled CSPRNG with byte-level GA crossover/mutation. The research contribution is the **structured (declarative v8 layout) framework** — GA helps UUIDs through *composition*, not randomness (see `results/`).

**Algorithms in `crates/genoid`:** `v4`, `v7`, `hash`, `mr` (insecure baseline), `geno` (pooled CSPRNG + byte-level GA crossover/mutation, RFC 9562 v8). Headless browser-parity: `cargo run -q -p genoid-bench -- browser`.

**Key tech:** Rust workspace (7 crates), Cargo (build/test/lint), changesets.

## Setup Commands

- Rust (`src/golden-check` only): Run Cargo through cargo gc: `cargo gc build`, `cargo gc test`, `cargo gc clippy`, and so on.
- Build workspace: `cargo build --workspace` (~40s cold, ~5s incremental)
- Test all crates: `cargo test --workspace` (~1min, 64 tests)
- Lint: `cargo clippy --workspace -- -D warnings`
- Paper gate: `cargo run -q -p genoid-tool -- check-paper paper/paper.tex` (~5s)
- Evidence gate: `cargo run -q -p genoid-tool -- verify-evidence .` (~5s)
- Install TinyTeX once per machine (official `install-bin-windows` script from tinytex.yihui.org, installs to `%APPDATA%\TinyTeX`): `latexmk -pdf paper.tex` inside `paper/` must build with zero errors before committing any `paper/*.tex` change

## Development Workflow

Run `cargo run -q -p genoid-tool -- gates` (nine gates, tested order in `gate_cmds`). Other bench variants (`--full`, `--structured`, `--repair-grid`, `--scaled`) via `cargo run -q -p genoid-bench -- --help`. Crate layout follows `crates/*/Cargo.toml`.

## Testing Instructions

- Run all tests: `cargo test --workspace` (~1min, includes browser-parity headless run)
- Run a subset: `cargo test -p genoid` (or `-p genoid-bench`, `-p genoid-stats`, `-p genoid-export`, `-p genoid-tool`, `-p genoid-shared`, `-p genoid-wasm`)
- Coverage expectation: **0 fail** before continuing.

**TDD discipline:** follow [`mattpocock/skills@tdd`](https://skills.sh/mattpocock/skills/tdd) — write the failing test first (red), then only enough implementation to pass (green). Confirm the public seam under test; tests verify behavior through public interfaces, never implementation details.

## Code Style

- **Lint/format:** `cargo clippy --workspace -- -D warnings` is the lint gate; `cargo fmt` formats. Keep diffs minimal and warning-free.
- **No comments unless asked** (project convention).
- **File org:** `crates/genoid` (pure lib, no I/O in core paths) + `crates/genoid-bench` (harness + bench CLIs) + `crates/genoid-tool` (paper/evidence CLIs) + `crates/genoid-export` (export/DB CLIs) + `crates/genoid-stats`, `crates/genoid-shared`, `crates/genoid-wasm` (npm bridge).
- **Imports/exports:** bins depend on lib crates by path; no network deps beyond crates.io. (Version nibble `0x8` is covered by `version_variant_nibbles` tests.)

**Response style (for this agent):** follow the installed `i-have-adhd` + `caveman` (full) skills; `README.md` additionally follows `research-paper-spj` (professional tone, no caveman in docs).

**Docs stay with code:** the change that adds a feature or fixes behavior updates its docs in the same commit — README numbers from the frozen artifact (never memory), CITATION.cff version/date on release, paper tables from archived results. A docs-only follow-up commit is a miss, not a workflow.

**Implementation-independent reporting:** describe the method, not the build. The manuscript states algorithms, guarantees, and measured behavior; it never names functions, modules, commands, paths, toolchains, or versions. A reader reimplementing from the paper alone should need no repository knowledge — evidence traceability lives in the artifact map and archived files, not in prose.

## Build and Deployment

- **Build:** `cargo build --workspace` (target/ is gitignored).
- **CI/CD:** see `.github/workflows/bench.yml` (3-OS matrix) and `collision.yml` (weekly scale).
- **Release:** changesets (metadata + git tags only; no npm registry). See Automatic versioning.

## Quality Gates (Agent workflow)

After every change to any `.rs` file, run `cargo run -q -p genoid-tool -- gates` (fmt → clippy → test → check:paper → evidence:verify → rejection → export → ci → browser). **Stop and fix on any failure — do not continue.**

- **Shell:** on Windows use the dedicated `grep`/`read` tools — never `head`, `tail`, `grep`, or `wc` pipes (they do not exist in this shell).
- **Background shells are unreliable here:** prefer foreground waits with generous timeouts for gate runs.
- **After any `paper/*.tex` change,** fully compile with `latexmk -pdf paper.tex` inside `paper/` and confirm zero errors.
- **After any change** that passes all gates, **ask the user** if they want a release commit. Do not push without explicit confirmation.

## Verification before completion (Iron Law)

No completion, "passing", "fixed", or "done" claim without **fresh verification evidence produced in the same turn**. Before asserting any status — or committing, tagging, releasing, or delegating — run the exact command that proves the claim, read its full output and exit code, and state the claim *with* that evidence. A prior run, "should pass", linter-only output, or an agent's self-reported success are never sufficient. A background task's completion notice is never sufficient either: verify its artifact on disk.

## Utilize multiple CPU cores

Fan CPU-bound work with independent units across all cores (same results, same order; only wall time drops). In Rust use `genoid-shared::map_pool` (order-preserving); single-threaded logic gains nothing from spawning tasks.

## Push Policy

A pre-push hook blocks every push unless the user explicitly confirmed it (then run with `GENOID_PUSH_OK=1`). The agent never pushes to `origin` automatically; ask the user first.

## Automatic Versioning

When a **worthy improvement** is completed and gates 1–7 are green, proactively cut a release with changesets — do **not** leave `package.json` stale.

**Worthy** = new feature/public API, completed experiment phase, bug fix, or significant results/docs addition. Trivial formatting/lint-only/comment-only changes are not worthy alone.

| Bump | When |
|---|---|
| **major** | breaking change to a public API or on-disk/sample format |
| **minor** | new feature, new public function, new baseline/experiment, or newly documented result |
| **patch** | bug fix, documentation correction, or behavior-preserving refactor |

1. `npx changeset add` (or write `.changeset/<name>.md`) with type + one-line summary.
2. `npm run version-packages` — bumps `package.json`, consumes the changeset (CHANGELOG generation disabled via `changelog: false`).
3. Add the `CHANGELOG.md` entry for `vX.Y.Z` in **Keep a Changelog** style: Summary, Highlights (emoji), Breaking Changes, Upgrade Guide, Known Issues, Dependencies Updated. Prepend above previous release.
4. Commit the bump (`package.json`, `CHANGELOG.md`, `.changeset/`).
5. Tag locally: `git tag -a vX.Y.Z -m "genoid X.Y.Z"`.
6. **Do NOT push automatically.** Ask the user before pushing `main` + tag to `origin`.
7. Only after the user pushes, create the GitHub Release: `gh release create vX.Y.Z --title "genoid X.Y.Z" --latest --notes-file <vX.Y.Z section>`.

Example: Phase A (new baselines + 10M collision scaling + NIST on baselines) → **minor** bump to `1.2.0`.

## Pull Request / Commit Guidelines

- Commit message: concise, matches repo style; never commit secrets.
- Title format: `[component] Brief description`.
- Required checks before submission: `cargo run -q -p genoid-tool -- gates` (commit-msg format `[component] Brief description` is hook-enforced).
- Do not update git config, skip hooks, or force-push unless explicitly requested.
- Tags alone do not create a Release page — use `gh release create` after push.
- Use `git twig new` instead of `git worktree add` for every new worktree. See `docs/agents/worktrees.md` for the full rules.
- For syntax/structure code searches, use `ast-grep`; see `docs/agents/ast-grep.md`.

## Security Considerations

- **Never** introduce code that exposes or logs secrets/keys. Never commit secrets or keys to the repository.
- `hash` uses Rust `sha2` + OS CSPRNG — sync; no runtime version requirement.
- `mr` (Math.random) is an **insecure baseline** — documented as such; do not present it as production-safe.
- Publishing/`npm publish` requires explicit user confirmation (gate 10). Releases are metadata + git tags only (no registry).
- Use full sentences for security warnings and irreversible-action confirmations (auto-clarity exception to caveman style).

## Debugging and Troubleshooting

- **Flaky stats gates:** tests run on seeded RNGs by default; OS-random runs may trip alpha noise — that is expected Type I noise, not a defect.

## Research Findings

Results live in `results/` (see `results/artifact-manifest.json`); claims in manuscripts must match archived artifacts, never memory.

## Structured framework

Composes declarative RFC 9562 v8 layouts; see `crates/genoid/src/structured.rs` and `cargo run -q -p genoid-bench -- structured`.

## Key Constraints

- Research paper must be <12 pages: after any `paper/*.tex` change, confirm the `latexmk` PDF is at most 11 pages before committing.
