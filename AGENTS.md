# GenoID

Novel GA-inspired UUIDv8 algorithm benchmarked against v4, v7, SHA-256 hash-derived, and Math.random baselines.

## Agent skills

### Issue tracker

Issues live in GitHub Issues. See `docs/agents/issue-tracker.md`.

### Triage labels

Triage uses the default five labels. See `docs/agents/triage-labels.md`.

### Domain docs

Domain documentation uses a single-context layout. See `docs/agents/domain.md`.
Research vocabulary is defined in `GLOSSARY.md`; use its terms in manuscripts and docs.

## Start here (next action)

1. Pick the task. Implement code → run the **Quality gates** (below). Docs/config only → run `cargo run -q -p genoid-tool -- check-paper paper/paper.tex` + `cargo run -q -p genoid-tool -- verify-evidence .` + ask before publish.
2. After any `.rs` change, the quality gates are the contract: clippy → test → check:paper → evidence:verify → bench-ci. Zero errors before continuing.
3. Never push or publish without explicit confirmation.

## Project Overview

GenoID is a Rust RFC 9562 v8 UUID library + CLIs + headless browser-parity benchmark. The proposed algorithm (`geno`) is a pooled CSPRNG with byte-level GA crossover/mutation. The research contribution is the **structured (declarative v8 layout) framework** — GA helps UUIDs through *composition*, not randomness (see Research findings).

**Architecture — 5 algorithms in `crates/genoid`:**
- `v4` — UUIDv4 (native OS CSPRNG baseline)
- `v7` — RFC 9562 UUIDv7 (48-bit timestamp + 74 random bits)
- `hash` — SHA-256 hash-derived (v5-style, sync)
- `mr` — Math.random (Xorshift128+, insecure baseline)
- `geno` — GenoID (pooled CSPRNG + byte-level GA crossover/mutation, RFC 9562 v8)

Benchmark variants (Fast v1–v3) live in git history under the deleted `src/scripts/bench.ts`; the headless browser-parity report is `cargo run -q -p genoid-bench -- browser` (static HTML via `genoid-browser`).

**Key tech:** Rust workspace (9 crates: genoid, genoid-bench, genoid-stats, genoid-export, genoid-tool, genoid-shared, genoid-browser, genoid-napi, genoid-wasm), Cargo (build/test/lint), changesets.

## Setup Commands

- Rust (`src/golden-check` only): Run Cargo through cargo gc: `cargo gc build`, `cargo gc test`, `cargo gc clippy`, and so on.
- Build workspace: `cargo build --workspace` (~40s cold, ~5s incremental)
- Test all crates: `cargo test --workspace` (~1min, 102 tests)
- Lint: `cargo clippy --workspace -- -D warnings`
- Paper gate: `cargo run -q -p genoid-tool -- check-paper paper/paper.tex` (~5s)
- Evidence gate: `cargo run -q -p genoid-tool -- verify-evidence .` (~5s)
- Install TinyTeX once per machine (official `install-bin-windows` script from tinytex.yihui.org, installs to `%APPDATA%\TinyTeX`): `latexmk -pdf paper.tex` inside `paper/` must build with zero errors before committing any `paper/*.tex` change

## Development Workflow

| Command | What | Time |
|---|---|---|
| `cargo build --workspace` | Compile all crates | ~40s cold |
| `cargo clippy --workspace -- -D warnings` | Lint all crates | ~1min |
| `cargo test --workspace` | All unit tests (102 across 9 crates, incl. WASM bridge) | ~1min |
| `cargo run -q -p genoid-tool -- check-paper paper/paper.tex` | Dash gate for `paper/paper.tex` | ~5s |
| `cargo run -q -p genoid-tool -- verify-evidence .` | Manifest claims vs committed artifacts | ~5s |
| `cargo run -q -p genoid-bench -- rejection` | O(k) vs (1/d)^k repair sweep → `results/rejection-sweep.json` | ~1min |
| `cargo run -q -p genoid-export` | SQLite index-locality → `results/db-sqlite.json` | ~30s |
| `cargo run -q -p genoid-bench -- ci` | CI-shaped benchmark + collisions | ~2min |
| `cargo run -q -p genoid-bench -- browser` | Headless browser-parity bench (6 algos) | ~1min |
| `cargo run -q -p genoid-bench -- structured` | E1–E6 structured experiments | ~1min |
| `cargo run -q -p genoid-bench -- full` | Format + speed + collision + uniformity | ~3min |
| `cargo run -q -p genoid-bench -- repair-grid` | Repair distribution grid | ~30s |
| `cargo run -q -p genoid-bench -- scaled` | Scaled exact-dedup collision (`GENOID_N`, default 200k) | varies |
| `cargo test -p genoid-stats` | Monobit/runs/chi-square/correlation + fast NIST-9 | ~30s |
| `open` the HTML from `genoid-browser` | Static benchmark report (replaces live page) | manual |

**Crates:**

| Crate | Responsibility |
|---|---|
| `crates/genoid` | Core lib: UUID generators, pooled GA, structured framework, layouts, baselines, compiled layouts, DB compiler |
| `crates/genoid-bench` | Bench harness: E1–E6, CI/browser/full/rejection/repair-grid/scaled/histogram, concurrent, Welch |
| `crates/genoid-stats` | In-house battery, fast NIST-9, Holm, evidence helpers |
| `crates/genoid-export` | Free/random-bit export, ablation/degraded/weak variants, golden seeded, SQLite locality, cluster |
| `crates/genoid-tool` | `check-paper`, `verify-evidence-tree`, CI consolidate |
| `crates/genoid-shared` | Bitwise/bounded-int/hex/need/seeded/sequence/cli/pool helpers |
| `crates/genoid-browser` | Static HTML benchmark report (same 6 ALGOS/tables as the old live page) |
| `crates/genoid-napi` | NAPI bridge (legacy): per-platform native JS API (`npm run bridge` used it before WASM) |
| `crates/genoid-wasm` | WASM bridge: the npm package's portable JS API, one `.wasm` for Node + browsers (`npm/genoid`, `npm run bridge`) |

## Testing Instructions

- Run all tests: `cargo test --workspace` (~1min; 102 tests across 9 crates, includes browser-parity headless run)
- Run a subset: `cargo test -p genoid` (or `-p genoid-bench`, `-p genoid-stats`, `-p genoid-export`, `-p genoid-tool`, `-p genoid-shared`, `-p genoid-browser`, `-p genoid-napi`, `-p genoid-wasm`)
- Lint (not a test but a gate): `cargo clippy --workspace -- -D warnings`
- Browser-parity: `cargo run -q -p genoid-bench -- browser` — asserts `GenoID-structured` present, 0 collisions
- Coverage expectation: **102 pass, 0 fail** before continuing.

**TDD discipline:** follow [`mattpocock/skills@tdd`](https://skills.sh/mattpocock/skills/tdd) — write the failing test first (red), then only enough implementation to pass (green). Confirm the public seam under test; tests verify behavior through public interfaces, never implementation details.

## Code Style

- **Lint/format:** `cargo clippy --workspace -- -D warnings` is the lint gate; `cargo fmt` formats. Keep diffs minimal and warning-free.
- **No comments unless asked** (project convention).
- **File org:** `crates/genoid` (pure lib, no I/O in core paths) + `crates/genoid-bench` (harness + bench CLIs) + `crates/genoid-tool` (paper/evidence CLIs) + `crates/genoid-export` (export/DB CLIs) + `crates/genoid-stats`, `crates/genoid-shared`, `crates/genoid-browser`.
- **Imports/exports:** bins depend on lib crates by path; no network deps beyond crates.io.
- **Naming/version:** GenoID version nibble is `0x8` (RFC 9562 custom/experimental), not `0x4`.

**Response style (for this agent):** follow the installed `i-have-adhd` + `caveman` (full) skills; `README.md` additionally follows `research-paper-spj` (professional tone, no caveman in docs).

**Live panel (only when one exists for the task):** if `livepanel/spec.json` exists in TEMP, after every merged work unit update its rows to the new state, rebuild via `scaffold.py --spec` + `build_page`, and re-show the page link. Match the view to the action: repeating loop → `ring`, staged drop-off → `funnel`, decide/retry workflow → `loop`, otherwise free-form. The page animates but never auto-refreshes: a rebuild + re-show per work unit is the whole mechanism.

**Docs stay with code:** the change that adds a feature or fixes behavior updates its docs in the same commit — README numbers from the frozen artifact (never memory), CITATION.cff version/date on release, paper tables from archived results. A docs-only follow-up commit is a miss, not a workflow.

**Implementation-independent reporting:** describe the method, not the build. The manuscript states algorithms, guarantees, and measured behavior; it never names functions, modules, commands, paths, toolchains, or versions. A reader reimplementing from the paper alone should need no repository knowledge — evidence traceability lives in the artifact map and archived files, not in prose.

## Build and Deployment

- **Build:** `cargo build --workspace` (target/ is gitignored).
- **Benchmark CLIs:** `cargo run -q -p genoid-bench -- <ci|browser|structured|full|rejection|repair-grid|scaled>` and `cargo run -q -p genoid-export` (SQLite matrix).
- **CI/CD:** `.github/workflows/bench.yml` runs `cargo test --workspace` + clippy + paper/evidence gates on a 3-OS matrix, plus release bench jobs. `.github/workflows/collision.yml` runs the weekly scaled collision test.
- **Release:** changesets (metadata + git tags only; no npm registry). See Automatic versioning.

## Quality Gates (Agent workflow)

After every change to any `.rs` file, run in order. **Stop and fix on any failure — do not continue.**

- **Shell:** on Windows use the dedicated `grep`/`read` tools — never `head`, `tail`, `grep`, or `wc` pipes (they do not exist in this shell).
- **Background shells are unreliable here:** prefer foreground waits with generous timeouts for gate runs.

1. `cargo clippy --workspace -- -D warnings` — lint, zero warnings.
2. `cargo test --workspace` — 102 pass, 0 fail.
3. `cargo run -q -p genoid-tool -- check-paper paper/paper.tex` — `paper.tex clean`. **After any `paper/*.tex` change, fully compile with `latexmk -pdf paper.tex` inside `paper/` and confirm zero errors.**
4. `cargo run -q -p genoid-tool -- verify-evidence .` — `EVIDENCE VERIFIED`.
5. `cargo run -q -p genoid-bench -- rejection` — no NaN/null cells, `results/rejection-sweep.json` written.
6. `cargo run -q -p genoid-export` — output written to `results/db-sqlite.json`.
7. `cargo run -q -p genoid-bench -- ci` — all collision rows PASS.
8. `cargo run -q -p genoid-bench -- browser` — 6-algo table, 0 collisions.
9. Fix any errors from above before continuing.
10. **After any change** that passes gates 1–8, **ask the user** if they want a release commit. Do not push without explicit confirmation.

### Visible wins (what "green" looks like)

| Gate | Pass condition |
|---|---|
| clippy | `cargo clippy` exits 0, zero warnings |
| test | **102 pass, 0 fail** |
| check:paper | `paper.tex clean` |
| evidence:verify | `EVIDENCE VERIFIED` |
| bench-rejection | no NaN/null cells, `results/rejection-sweep.json` written |
| bench-db | output written to `results/db-sqlite.json` |
| bench-ci | all collision rows PASS |
| browser | 6-algo table, 0 collisions |

## Verification before completion (Iron Law)

No completion, "passing", "fixed", or "done" claim without **fresh verification evidence produced in the same turn**. Before asserting any status — or committing, tagging, releasing, or delegating — run the exact command that proves the claim, read its full output and exit code, and state the claim *with* that evidence. A prior run, "should pass", linter-only output, or an agent's self-reported success are never sufficient. A background task's completion notice is never sufficient either: verify its artifact on disk.

## Utilize multiple CPU cores

Any CPU-bound task with independent units (separate files/samples/sub-tests) must be fanned out across all cores, not run strictly in series. Keep output byte-for-byte identical to the serial run (same results, same order); only wall time drops. Use the right primitive:
- **Child processes** (`execFile` + pool capped at `os.cpus().length`) — e.g. dieharder.
- **threads** — CPU-bound work fans out across cores (`genoid-shared::map_pool`, order-preserving; `genoid-bench -- scaled` fans shards across threads). Single-threaded logic gains nothing from spawning tasks.
- **`ProcessPoolExecutor`** — Python/numpy/scipy (releases GIL), e.g. `nist-bridge.py`.

## Push Policy

The agent never pushes to `origin` automatically. Commit changes locally (incl. release commits + tags), then ask the user to push when a feature is complete. Do not run `git push` unless explicitly requested.

## Automatic Versioning

When a **worthy improvement** is completed and gates 1–7 are green, proactively cut a release with changesets — do **not** leave `package.json` stale.

**Worthy** = new feature/public API, completed experiment phase, bug fix, or significant results/docs addition. Trivial formatting/lint-only/comment-only changes are not worthy alone.

| Bump | When |
|---|---|
| **major** | breaking change to a public API or on-disk/sample format |
| **minor** | new feature, new public function, new baseline/experiment, or newly documented result |
| **patch** | bug fix, documentation correction, or behavior-preserving refactor |

1. `bun x changeset add` (or write `.changeset/<name>.md`) with type + one-line summary.
2. `bun run version-packages` — bumps `package.json`, consumes the changeset (CHANGELOG generation disabled via `changelog: false`).
3. Add the `CHANGELOG.md` entry for `vX.Y.Z` in **Keep a Changelog** style: Summary, Highlights (emoji), Breaking Changes, Upgrade Guide, Known Issues, Dependencies Updated. Prepend above previous release.
4. Commit the bump (`package.json`, `CHANGELOG.md`, `.changeset/`).
5. Tag locally: `git tag -a vX.Y.Z -m "genoid X.Y.Z"`.
6. **Do NOT push automatically.** Ask the user before pushing `main` + tag to `origin`.
7. Only after the user pushes, create the GitHub Release: `gh release create vX.Y.Z --title "genoid X.Y.Z" --latest --notes-file <vX.Y.Z section>`.

Example: Phase A (new baselines + 10M collision scaling + NIST on baselines) → **minor** bump to `1.2.0`.

## Pull Request / Commit Guidelines

- Commit message: concise, matches repo style; never commit secrets.
- Title format: `[component] Brief description`.
- Required checks before submission: `cargo clippy --workspace -- -D warnings`, `cargo test --workspace` (and `cargo run -q -p genoid-bench -- browser` for browser-parity changes).
- Do not update git config, skip hooks, or force-push unless explicitly requested.
- Tags alone do not create a Release page — use `gh release create` after push.
- Use `git twig new` instead of `git worktree add` for every new worktree. See `docs/agents/worktrees.md` for the full rules.
- For code searches that need syntax or structure, use `ast-grep --lang <language> -p '<pattern>'` by default; reach for a text search only when the user asks for a plain-text search. See `docs/agents/ast-grep.md`.

## Security Considerations

- **Never** introduce code that exposes or logs secrets/keys. Never commit secrets or keys to the repository.
- `hash` uses Rust `sha2` + OS CSPRNG — sync; no runtime version requirement.
- `mr` (Math.random) is an **insecure baseline** — documented as such; do not present it as production-safe.
- Publishing/`npm publish` requires explicit user confirmation (gate 10). Releases are metadata + git tags only (no registry).
- Use full sentences for security warnings and irreversible-action confirmations (auto-clarity exception to caveman style).

## Debugging and Troubleshooting

- **Stale `target/`:** `cargo build --workspace` rebuilds; `target/` is gitignored.
- **Rust version:** stable via `rustup` (1.89+; `getrandom` + `std::thread::scope` required).
- **Version nibble:** GenoID uses `0x8`, not `0x4`.
- **Flaky stats gates:** monobit/chi-square/histogram tests run on seeded RNG by default; OS-random runs may trip alpha noise — that is expected Type I noise, not a defect.

## Research Findings

| Finding | Detail |
|---|---|
| GA is cosmetic on CSPRNG | All ablation variants (raw-v8, full, xonly, monly) pass NIST. CSPRNG is sole source of quality. |
| GA cannot be assessed on weak entropy at 1.2M bits | Math.random (Xorshift128+) passes all 15 NIST tests at 1.22M bits — no failures to "rescue". 100M+ bits needed to see Xorshift128+ weaknesses. |
| GA cannot rescue controlled degradations | Across 5 degraded sources (biased, correlation, range-restricted, periodic, LCG), GA failed to fix any core structural failures. In 2 cases, GA worsened quality. |
| GA is architectural, not statistical | The GA framework's value is in v8 UUID composition (pooling, parallelism, structured data embedding). It does not improve, and occasionally degrades, statistical randomness. |
| 34B > 16B for CSPRNG samples | **Corrected by scan (`src/scripts/export-rank-scan.ts`, T=60 trials/size, 1M bits/trial):** `binary_matrix_rank` false-positive rate is ~1.7% and roughly *uniform* across draw sizes 16/20/24/28/32/34B. Matches expected Type II/α noise (~1% at p<0.01), NOT a draw-size effect. |

## Structured (declarative v8 layout) framework — GenoID v2 direction

GA genuinely helps UUIDs only through *composition*, not randomness. Implemented in `crates/genoid` (`V8Layout`/`V8Field`, `gen_structured_single`, `compose_structured`, `repair_constraints`, `copy_field`, `get_field_value`, `force_version_variant`) and validated by `cargo run -q -p genoid-bench -- structured` (E1–E6) + `cargo test -p genoid-export` + `src/scripts/nist-bridge.py`.

| RQ | Experiment | Result |
|---|---|---|
| RQ1 composition correctness | E1: 1.5M structured-field checks | 0 mismatches, 0 constraint violations |
| RQ2 GA repair vs rejection | E2: constrained fields k=1..6 | GA repairs/UUID ≈ k (O(k·8)); rejection = 64^k trials (k=6 → 6.9e10) |
| RQ3 statistical quality | E3/E4/E5: dbkey, 2M UUIDs | 0 collisions (p=0.5 at n=2.71e18); uniformity max dev 0.0053 |
| RQ3 NIST | struct-dbkey / multitenant / eventsourcing | all 15 SP 800-22 tests PASS |
| RQ4 throughput | E6 + browser | Node: v4 7.3M/s, GenoID-structured 0.4M/s (≈19× slower). Browser (Playwright): v4 1.65M/s, GenoID-structured 0.52M/s (≈3× slower vs v4 in-browser; ≈24× slower vs base GenoID pool). Native `crypto.randomUUID` far slower in-browser, narrowing the gap. |

**Two critical bugs found and fixed:**
1. *32-bit truncation* — `getFieldValue`/`setFieldBytes` used 32-bit integer math; fields >32 bits lost high bits → catastrophic NIST bias (multitenant hit 19.6% ones). Fixed with bit-by-bit `Number` arithmetic.
2. *Single-parent population* — structured fields written to only one pooled parent while `fieldSelect` could pick either → ~50% of children inherited garbage (e.g. `tenant`=3239 instead of ≤8). Fixed by populating every structured field in **both** parents.

**Prior art:** no academic GA-for-UUID paper exists; `pg_uuid_v8` (May 2026, steganographic timestamps via XOR/AES, code-only) is closest. Contribution = declarative RFC 9562 v8 layout composition + constraint-guided mutation as repair.

## Scripts Reference

All `src/scripts/*.ts` entry points are deleted; the Rust CLIs below replace them:

| Deleted script | Rust replacement |
|---|---|
| `bench-ci`, `bench`, `bench-structured`, `playwright` | `cargo run -q -p genoid-bench -- <ci\|full\|structured\|browser>` |
| `bench-rejection`, `bench-repair-grid` | `cargo run -q -p genoid-bench -- <rejection\|repair-grid>` (writes `results/*.json`) |
| `bench-db`, `bench-sqlite`, `bench-cluster` | `cargo run -q -p genoid-export` (SQLite matrix → `results/db-sqlite.json`); cluster/locality covered by `cargo test -p genoid-export` |
| `bench-concurrent`, `collision-100m`, `histogram-*` | `cargo test -p genoid-bench <concurrent\|scaled\|histo>`; weekly scale via `cargo run -q -p genoid-bench -- scaled` |
| `stats`, `stats-evidence`, `export-*` | `cargo test -p genoid-stats` / `cargo test -p genoid-export <export\|seeded\|golden>` |
| `check-paper`, `verify-evidence`, `ci-consolidate` | `cargo run -q -p genoid-tool -- <check-paper\|verify-evidence\|consolidate>` |
| `export-golden` / `verify-golden-hashes` | `cargo test -p genoid-export golden` (vectors regenerate from Rust seeded export) |
| `dieharder`, `practrand`, `run-testu01`, `bench-db-native` | No Rust port: external binaries / live services. Dropped; see risk note. |

## Key Constraints

- **Rust is the only runtime.** Node/Bun/Deno/Playwright harnesses are deleted; CI runs `cargo` only.
- GenoID version nibble is `0x8` (not `0x4`).
- Research paper must be <12 pages: after any `paper/*.tex` change, confirm the `latexmk` PDF is at most 11 pages before committing.
- `genoid-browser::render_report` is pure — no DOM, no I/O.
- `tsconfig*.json` are deleted; there is no TypeScript left to configure.

## Releasing

GenoID uses [changesets](https://github.com/changesets/changesets) for version management (no npm publish — version is metadata + git tags only).

| Command | What |
|---|---|
| `bun x changeset add` | Describe a change → writes a file in `.changeset/` |
| `bun run version-packages` | Bumps `package.json`, consumes the changeset |
| `git tag -a vX.Y.Z -m "genoid X.Y.Z"` | Tag locally (skip `changeset publish`) |

Workflow: add changeset → `version-packages` → write `CHANGELOG.md` entry manually (Keep a Changelog) → commit bump → tag. `commit: false` in `.changeset/config.json`, so changesets never auto-commits.
