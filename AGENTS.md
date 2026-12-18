# GenoID

Declarative RFC 9562 v8 UUID layouts with exact bounded-draw repair, benchmarked against v4, v7, SHA-256 hash-derived, and a real Xorshift128+ baseline.

Follow [coding-standards](.agents/skills/coding-standards/SKILL.md) on every code change.

Apply the `i-have-adhd` and `simple-english` skills to every reply.

Use the `cyclomatic-complexity` skill on every code change.

## Start here (next action)

1. Pick the task. Implement code → run `cargo run -q -p genoid-tool -- gates` (all nine gates in order, stops on first failure). Docs/config only → run `cargo run -q -p genoid-tool -- check-paper paper/paper.tex` + `cargo run -q -p genoid-tool -- verify-evidence .` + ask before publish.
2. After any `.rs` change, the gates are the contract. Zero errors before continuing.
3. Never push or publish without explicit confirmation.

## Project Overview

GenoID is a Rust RFC 9562 v8 UUID library + CLIs + headless browser-parity benchmark. The default `geno` generator is a direct 16-byte OS CSPRNG draw; a plain buffer is the throughput path. The legacy 256-entry GA pool is an ablation only: it consumes 34 bytes per ID, and a plain buffer matches it at half the bytes per ID. The research contribution is the **structured (declarative v8 layout) framework** with exact bounded-draw repair (see `docs/spec/genoid-v8-layout.md`).

**Algorithms in `crates/genoid`:** `v4`, `v7`, `hash`, `mr` (real Xorshift128+ baseline), `geno` (direct CSPRNG, RFC 9562 v8), `legacy pool` (GA ablation). Rust headless benchmark: `cargo run -q -p genoid-bench -- browser`; the real browser matrix runs in CI. Showdown: `cargo run -q -p genoid-bench --release -- showdown`.

**Key tech:** Rust workspace (7 crates), Cargo (build/test/lint), changesets.

## Setup Commands

- Rust (`src/golden-check` only): Run Cargo through cargo gc: `cargo gc build`, `cargo gc test`, `cargo gc clippy`, and so on.
- Build workspace: `cargo build --workspace` (~40s cold, ~5s incremental)
- Test all crates: `cargo test --workspace` (~1min)
- Lint: `cargo clippy --workspace -- -D warnings`
- Paper gate: `cargo run -q -p genoid-tool -- check-paper paper/paper.tex` (~5s)
- Rebuild the npm WASM: the active `rustc` may be a standalone GNU install without the wasm sysroot. Point `RUSTC` at the rustup toolchain, then build and bind:
  `$env:RUSTC='C:\Users\manoh\.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\rustc.exe'`;
  `cargo build --profile wasm-release -p genoid-wasm --target wasm32-unknown-unknown --target-dir target-wasm`;
  `wasm-bindgen --target web --out-dir npm/genoid/wasm target-wasm/wasm32-unknown-unknown/wasm-release/genoid_wasm.wasm`;
  `wasm-opt -Oz --strip-debug npm/genoid/wasm/genoid_wasm_bg.wasm -o /tmp/genoid_wasm_bg.wasm && mv /tmp/genoid_wasm_bg.wasm npm/genoid/wasm/genoid_wasm_bg.wasm`;
  `npm run bridge`.
- Evidence gate: `cargo run -q -p genoid-tool -- verify-evidence .` (~5s)
- Install TinyTeX once per machine (official `install-bin-windows` script from tinytex.yihui.org, installs to `%APPDATA%\TinyTeX`): `latexmk -pdf paper.tex` inside `paper/` must build with zero errors before committing any `paper/*.tex` change

## Development Workflow

Run `cargo run -q -p genoid-tool -- gates` (nine gates, tested order in `gate_cmds`). Other bench variants (`--full`, `--structured`, `--repair-grid`, `--scaled`) via `cargo run -q -p genoid-bench -- --help`. Crate layout follows `crates/*/Cargo.toml`.

## Testing Instructions

- Run all tests: `cargo test --workspace` (~1min; the browser-parity matrix runs in CI)
- Run a subset: `cargo test -p genoid` (or `-p genoid-bench`, `-p genoid-stats`, `-p genoid-export`, `-p genoid-tool`, `-p genoid-shared`, `-p genoid-wasm`)
- Coverage expectation: **0 fail** before continuing.

## Code Style

- **Lint/format:** `cargo clippy --workspace -- -D warnings` is the lint gate; `cargo fmt` formats. Keep diffs minimal and warning-free.
- **No comments unless asked** (project convention).
- **File org:** `crates/genoid` (pure lib, no I/O in core paths) + `crates/genoid-bench` (harness + bench CLIs) + `crates/genoid-tool` (paper/evidence CLIs) + `crates/genoid-export` (export/DB CLIs) + `crates/genoid-stats`, `crates/genoid-shared`, `crates/genoid-wasm` (npm bridge).
- **Imports/exports:** bins depend on lib crates by path; no network deps beyond crates.io. (Version nibble `0x8` is covered by `version_variant_nibbles` tests.)

## Lean model (`lean/`)

Proof work follows the `leanprover/skills` set (pinned `7d3da02`, installed under
`.agents/skills/`, gitignored; clone the repo there if missing): `lean-proof` governs
this directory; the other eight target upstream work, and their preconditions are
recorded with checks in `docs/agents/lean-skills.md`. The model
stays zero-dependency and axiom-free (`propext`, `Quot.sound`). Run `lake build` and
`sh lean/check-axioms.sh` before committing; the audit also runs in pre-commit when
`lake` is present, and implementation parity runs in `.github/workflows/lean.yml`. Parity is differential testing, never refinement —
do not describe it otherwise.

## Build and Deployment

- **Build:** `cargo build --workspace` (target/ is gitignored).
- **CI/CD:** see `.github/workflows/bench.yml` (3-OS matrix), `collision.yml` (weekly scale), `lean.yml` (Lean↔Rust parity).
- **Release:** changesets (metadata + git tags only; no npm registry): `npx changeset add` → `npm run version-packages` → CHANGELOG entry → commit → tag. Never push without explicit confirmation.

## Quality Gates (Agent workflow)

After every change to any `.rs` file, run `cargo run -q -p genoid-tool -- gates` (fmt → clippy → test → check:paper → evidence:verify → rejection → export → ci → wasm bridge). **Stop and fix on any failure — do not continue.**

- **Shell:** on Windows use the dedicated `grep`/`read` tools — never `head`, `tail`, `grep`, or `wc` pipes (they do not exist in this shell).
- **Background shells are unreliable here:** prefer foreground waits with generous timeouts for gate runs.
- **After any `paper/*.tex` change,** fully compile with `latexmk -pdf paper.tex` inside `paper/` and confirm zero errors.
- **After any change to a `#[cfg(...)]`-gated import or item,** check the other platform: `rustup target add x86_64-pc-windows-msvc` once, then `cargo check -p genoid --lib --target x86_64-pc-windows-msvc`. A stray `#[cfg(unix)]` on a shared import compiles here and fails CI on Windows.
- **After any change** that passes all gates, **ask the user** if they want a release commit. Do not push without explicit confirmation.

## Push Policy

A pre-push hook blocks every push unless the user explicitly confirmed it (then run with `GENOID_PUSH_OK=1`). The agent never pushes to `origin` automatically; ask the user first.

## Pull Request / Commit Guidelines

- Commit message: concise, matches repo style; never commit secrets.
- Title format: `[component] Brief description`.
- Required checks before submission: `cargo run -q -p genoid-tool -- gates` (commit-msg format `[component] Brief description` is hook-enforced).
- Do not update git config, skip hooks, or force-push unless explicitly requested.
- Tags alone do not create a Release page — use `gh release create` after push.
- Use `git twig new` instead of `git worktree add` for every new worktree. See `docs/agents/worktrees.md` for the full rules.
- For any code search that needs syntax or structure, use ast-grep. Use text search only when the user asks for it; see `docs/agents/ast-grep.md`.

## Manuscript rule (paper.tex)

Academic prose only. The paper describes the method, the guarantees and the
measured behaviour; it never leaks the build:

- no file paths or module paths, no crate or directory names;
- no commands, flags or harness names;
- no source-level identifiers (function, type, field or test names);
- no version numbers of our own tools; standards and external products are
  named normally (RFC 9562, SQLite, PostgreSQL, Kani), and citations keep
  their URLs.

A reader reimplementing from the paper alone must need no repository
knowledge; traceability lives in the artifact map and the archived files,
not in prose. `cargo run -q -p genoid-tool -- check-paper paper/paper.tex`
enforces this (rule `code-leak`), together with the dash rules.

## Key Constraints

- Research paper is an IEEEtran journal manuscript, at most 16 pages: after any `paper/*.tex` change, confirm the `latexmk` PDF is at most 16 pages and run `python3 scripts/check-ieee-paper.py` before committing.

## Agent skills

### Issue tracker

GitHub issues in `mmmmaharshi/geno-id`, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default triage roles, label strings unchanged. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` and `docs/adr/`. See `docs/agents/domain.md`.
