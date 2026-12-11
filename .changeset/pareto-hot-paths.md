---
"@manohar_maharshi/genoid": patch
---

Cut redundant work on three hot paths without changing a single byte of output. `golden_seeded` compiles the layout once instead of validating it per ID; the bit-stream exporter uses a per-mask byte lookup and buffered writes instead of per-bit iteration; `mask` derives the layout fingerprint once per call instead of once per encrypted field. Durable saves skip the directory fsync when the target entry already exists. Measured on one host, median of alternating runs: bit-stream export 1.5-1.9x, seeded golden export 1.7x, masked sealing 1.2x, durable save 1.1x.
