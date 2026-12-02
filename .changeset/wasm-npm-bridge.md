---
"@manohar_maharshi/genoid": major
---

Portable npm package: replace the per-platform NAPI addon with a single WebAssembly engine (`crates/genoid-wasm`), so `npm i` + `import` works on every platform and in browsers with no native build. ESM-only entry (`npm/genoid/index.js`); restores the historical `completeLayout` export alongside `genStructuredGenoID`. Rust adds `gen_v7_at` / `gen_structured_single_at` / `gen_structured_many_at` timestamp-parameterized variants and fixes monotonic counters to advance once per emitted ID instead of once per pooled parent.
