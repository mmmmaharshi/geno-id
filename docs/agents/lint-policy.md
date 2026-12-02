# Lint policy

## Scope

`cargo clippy --workspace -- -D warnings` is the lint gate: zero warnings, no exceptions. `cargo fmt` formats; keep diffs minimal.

## Rules of thumb

- Fix the code, not the lint. `#[allow(...)]` needs a one-line reason comment naming what the lint cannot see.
- Prefer iterators and slices over index loops (`copy_from_slice`, `iter_mut().take(n)`).
- Public APIs return `Result` with a message; only tests may `unwrap`.
- Statistical tests run on seeded RNGs so CI is deterministic; OS-random draws belong in benches, not assertions.
